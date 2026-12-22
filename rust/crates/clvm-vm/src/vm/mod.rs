//! The VM object and its shared helpers: stack access, formatting, coercion,
//! tracebacks and error raising.

use clvm_core::{
    format_number, CallFrame, CallResult, GcRef, RuntimeErrorSignal, VMState, Value, VmSignal,
};

/// Result type of VM operations: a value or a non-local exit.
pub type VmResult<T> = Result<T, VmSignal>;

pub mod call;
pub mod entry;
pub mod exec;
pub mod interp;
pub mod ops;
pub mod relay;

pub use relay::RelayOutcome;

/// Maximum metamethod chain, mirroring `kMaxMetaChain`.
pub(crate) const MAX_META_CHAIN: i32 = 100;
/// Maximum call frames, mirroring `kMaxCallFrames`.
pub(crate) const MAX_CALL_FRAMES: usize = 50_000;

/// The interpreter, mirroring `clvm::VM`.
pub struct VM<'a> {
    /// Runtime state.
    pub state: &'a mut VMState,
}

impl<'a> VM<'a> {
    /// Wrap a runtime state.
    pub fn new(state: &'a mut VMState) -> Self {
        Self { state }
    }

    // ========================================================================
    // Stack and frame access
    // ========================================================================

    /// Coroutine object.
    pub(crate) fn co(&self, co: GcRef) -> &clvm_core::GCCoroutine {
        self.state.coroutine(co).expect("coroutine handle is live")
    }

    /// Coroutine object, mutably.
    pub(crate) fn co_mut(&mut self, co: GcRef) -> &mut clvm_core::GCCoroutine {
        self.state
            .coroutine_mut(co)
            .expect("coroutine handle is live")
    }

    /// Stack slot.
    pub(crate) fn get(&self, co: GcRef, idx: usize) -> Value {
        self.state.co_get(co, idx)
    }

    /// Write a stack slot, growing first.
    pub(crate) fn set(&mut self, co: GcRef, idx: usize, v: Value) {
        self.state.co_set(co, idx, v);
    }

    /// Stack top.
    pub(crate) fn top(&self, co: GcRef) -> usize {
        self.state.co_top(co)
    }

    /// Set stack top.
    pub(crate) fn set_top(&mut self, co: GcRef, top: usize) {
        self.state.co_set_top(co, top);
    }

    /// Grow the stack.
    pub(crate) fn ensure(&mut self, co: GcRef, needed: usize) {
        self.state.co_ensure_stack(co, needed);
    }

    /// Current frame.
    pub(crate) fn frame(&self, co: GcRef) -> Option<&CallFrame> {
        self.co(co).frames.last()
    }

    /// Current frame, mutably.
    pub(crate) fn frame_mut(&mut self, co: GcRef) -> Option<&mut CallFrame> {
        self.co_mut(co).frames.last_mut()
    }

    /// Current frame count.
    pub(crate) fn frame_depth(&self, co: GcRef) -> usize {
        self.co(co).frames.len()
    }

    /// Register index of the current frame's base.
    pub(crate) fn base(&self, co: GcRef) -> usize {
        self.frame(co).map_or(0, |f| f.base)
    }

    /// The current frame's prototype, when it runs a Lua closure.
    pub(crate) fn current_proto(&self, co: GcRef) -> Option<GcRef> {
        let closure = self.frame(co).and_then(|f| f.closure)?;
        self.state.closure(closure).and_then(|c| c.proto)
    }

    /// Saved top for the current frame, mirroring `callBaseForCurrentFrame`.
    pub(crate) fn call_base_for_current_frame(&self, co: GcRef) -> usize {
        let mut saved_top = self.top(co);
        if let Some(frame) = self.frame(co) {
            if let Some(closure) = frame.closure {
                if let Some(proto) = self.state.closure(closure).and_then(|c| c.proto) {
                    let min_top = frame.base
                        + self
                            .state
                            .proto(proto)
                            .map_or(0, |p| p.max_stack_size.max(0) as usize);
                    if saved_top < min_top {
                        saved_top = min_top;
                    }
                }
            }
        }
        saved_top
    }

    /// Minimum top the current Lua frame needs, if any.
    pub(crate) fn caller_min_top(&self, co: GcRef) -> Option<usize> {
        let frame = self.frame(co)?;
        let closure = frame.closure?;
        let proto = self.state.closure(closure)?.proto?;
        Some(frame.base + self.state.proto(proto)?.max_stack_size.max(0) as usize)
    }

    // ========================================================================
    // Value formatting
    // ========================================================================

    /// Format a number like the C++ `VM::formatNumber`.
    pub fn format_number(n: f64) -> String {
        format_number(n)
    }

    /// Convert a value to text, invoking `__tostring`, mirroring
    /// `VM::valueToString`. The result is raw bytes because Luau strings are
    /// byte strings.
    pub fn value_to_string(&mut self, co: GcRef, v: Value) -> VmResult<Vec<u8>> {
        if let Value::String(s) = v {
            return Ok(self
                .state
                .string_bytes(s)
                .map(|b| b.to_vec())
                .unwrap_or_default());
        }
        match v {
            Value::Nil => return Ok(b"nil".to_vec()),
            Value::Boolean(b) => {
                return Ok(if b {
                    b"true".to_vec()
                } else {
                    b"false".to_vec()
                })
            }
            Value::Number(n) => return Ok(Self::format_number(n).into_bytes()),
            Value::Vector(vec) => {
                let text = format!(
                    "{}, {}, {}",
                    Self::format_number(vec.x as f64),
                    Self::format_number(vec.y as f64),
                    Self::format_number(vec.z as f64)
                );
                return Ok(text.into_bytes());
            }
            _ => {}
        }

        // __tostring metamethod
        let to_string_mm = self
            .state
            .tm_to_string
            .map(|tm| self.state.get_metamethod(v, tm))
            .unwrap_or(Value::Nil);
        if !to_string_mm.is_nil() {
            let res = self.call_value(Some(co), to_string_mm, &[v], 1)?;
            if let Some(first) = res.first() {
                if let Value::String(s) = *first {
                    return Ok(self
                        .state
                        .string_bytes(s)
                        .map(|b| b.to_vec())
                        .unwrap_or_default());
                }
                if let Value::Number(n) = *first {
                    return Ok(Self::format_number(n).into_bytes());
                }
                return self.raise(Some(co), "'__tostring' must return a string", 1);
            }
        }

        // Pointer-style display, honouring the native address override.
        let mut display_addr = v.as_gc().map_or(0, |r| r.raw());
        if let Value::Native(r) = v {
            if let Some(addr) = self.state.native(r).map(|n| n.native_address_override) {
                if addr != 0 {
                    display_addr = addr as u64;
                }
            }
        } else if let Value::Coroutine(r) = v {
            if let Some(addr) = self.state.coroutine(r).map(|c| c.native_address_override) {
                if addr != 0 {
                    display_addr = addr as u64;
                }
            }
        }
        Ok(format!("{}: 0x{:016x}", self.state.type_name(v), display_addr).into_bytes())
    }

    /// `value_to_string` rendered as UTF-8, for error messages.
    pub fn value_to_string_lossy(&mut self, co: GcRef, v: Value) -> VmResult<String> {
        Ok(String::from_utf8_lossy(&self.value_to_string(co, v)?).into_owned())
    }

    /// Coerce a value to a number, mirroring `VM::tryCoerceNumber`.
    pub fn try_coerce_number(&self, v: Value) -> Option<f64> {
        match v {
            Value::Number(n) => Some(n),
            Value::String(s) => {
                let bytes = self.state.string_bytes(s)?;
                parse_number(bytes)
            }
            _ => None,
        }
    }

    /// Coerce with the C++ reference-output shape.
    pub fn coerce_number(&self, v: Value) -> Option<f64> {
        self.try_coerce_number(v)
    }

    // ========================================================================
    // Traceback and errors
    // ========================================================================

    /// Format a traceback, mirroring `VM::buildTraceback`.
    pub fn build_traceback(&self, co: Option<GcRef>, header: &str, skip_levels: i32) -> String {
        let mut out = String::new();
        if !header.is_empty() {
            out.push_str(header);
            out.push('\n');
        }
        out.push_str("stack traceback:");
        let Some(co) = co else { return out };
        let total = self.co(co).frames.len() as i32;
        let start = total - 1 - skip_levels.max(0);
        let mut i = start;
        while i >= 0 {
            let Some(frame) = self.co(co).frames.get(i as usize) else {
                break;
            };
            out.push_str("\n\t");
            if let Some(closure) = frame.closure {
                if let Some(proto_ref) = self.state.closure(closure).and_then(|c| c.proto) {
                    if let Some(p) = self.state.proto(proto_ref) {
                        let mut line = p.line_defined;
                        if !p.code.is_empty() {
                            let pc_idx = (frame.pc - 1).clamp(0, p.code.len() as i32 - 1);
                            line = p.code[pc_idx as usize].line;
                        }
                        out.push_str(&p.source_name);
                        out.push(':');
                        out.push_str(&line.to_string());
                        out.push_str(": in ");
                        if p.debug_name == "[main]" {
                            out.push_str("main chunk");
                        } else if !p.debug_name.is_empty() && p.debug_name != "[anonymous]" {
                            out.push_str("function '");
                            out.push_str(&p.debug_name);
                            out.push('\'');
                        } else {
                            out.push_str("function <");
                            out.push_str(&p.source_name);
                            out.push(':');
                            out.push_str(&p.line_defined.to_string());
                            out.push('>');
                        }
                    }
                }
            } else if let Some(native) = frame.native {
                if let Some(n) = self.state.native(native) {
                    out.push_str("[C]: in function '");
                    out.push_str(&n.name);
                    out.push('\'');
                }
            } else {
                out.push_str("[C]: in ?");
            }
            i -= 1;
        }
        out
    }

    /// Raise a runtime error, mirroring `VM::runtimeError`.
    pub fn runtime_error(&mut self, co: Option<GcRef>, msg: &str, level: i32) -> VmSignal {
        let mut full_msg = msg.to_string();
        if let Some(co) = co {
            if level > 0 {
                let total = self.co(co).frames.len() as i32;
                let mut lua_count = 0;
                let mut i = total - 1;
                while i >= 0 {
                    let frame = &self.co(co).frames[i as usize];
                    if let Some(closure) = frame.closure {
                        if let Some(proto_ref) = self.state.closure(closure).and_then(|c| c.proto) {
                            lua_count += 1;
                            if lua_count >= level {
                                if let Some(p) = self.state.proto(proto_ref) {
                                    let mut ln = p.line_defined;
                                    if !p.code.is_empty() {
                                        let pc_idx =
                                            (frame.pc - 1).clamp(0, p.code.len() as i32 - 1);
                                        ln = p.code[pc_idx as usize].line;
                                    }
                                    full_msg = format!("{}:{}: {}", p.source_name, ln, msg);
                                }
                                break;
                            }
                        }
                    }
                    i -= 1;
                }
            }
        }

        let err_str = self.state.intern_str(&full_msg);
        let traceback = self.build_traceback(co, &full_msg, 0);
        if let Some(co) = co {
            let thread = self.co_mut(co);
            thread.error_object = Value::String(err_str);
            thread.last_traceback = traceback.clone();
        }
        VmSignal::Error(RuntimeErrorSignal {
            err_val: Value::String(err_str),
            message: full_msg,
            traceback,
            level,
        })
    }

    /// Raise a runtime error as a `Result` error.
    pub fn raise<T>(
        &mut self,
        co: Option<GcRef>,
        msg: impl Into<String>,
        level: i32,
    ) -> VmResult<T> {
        let msg = msg.into();
        Err(self.runtime_error(co, &msg, level))
    }

    /// Raise an arbitrary error value, mirroring `VM::raiseValueError`.
    pub fn raise_value<T>(&mut self, co: Option<GcRef>, err_obj: Value, level: i32) -> VmResult<T> {
        if let Value::String(s) = err_obj {
            let bytes = self
                .state
                .string_bytes(s)
                .map(|b| b.to_vec())
                .unwrap_or_default();
            let text = String::from_utf8_lossy(&bytes).into_owned();
            return self.raise(co, text, level);
        }
        let message =
            self.value_to_string_lossy(co.unwrap_or_else(|| self.state.current_thread()), err_obj)?;
        let traceback = self.build_traceback(co, &message, 0);
        if let Some(co) = co {
            let thread = self.co_mut(co);
            thread.error_object = err_obj;
            thread.last_traceback = traceback.clone();
        }
        Err(VmSignal::Error(RuntimeErrorSignal {
            err_val: err_obj,
            message,
            traceback,
            level,
        }))
    }

    /// Copy `count` values starting at `src` into a fresh vector.
    pub(crate) fn collect_values(&self, co: GcRef, src: usize, count: usize) -> Vec<Value> {
        (0..count).map(|i| self.get(co, src + i)).collect()
    }

    /// Copy `values` to `dst`, growing the stack first.
    pub(crate) fn write_values(&mut self, co: GcRef, dst: usize, values: &[Value]) {
        self.ensure(co, dst + values.len() + 8);
        for (i, v) in values.iter().enumerate() {
            self.set(co, dst + i, *v);
        }
    }
}

/// Parse a string as a number with C `strtod` semantics (the whole trimmed
/// string must be consumed), returning `None` otherwise.
pub fn parse_number(bytes: &[u8]) -> Option<f64> {
    // Trim ASCII whitespace like the C++ code does before strtod.
    let is_space = |b: u8| b.is_ascii_whitespace();
    let first = bytes.iter().position(|&b| !is_space(b))?;
    let last = bytes.iter().rposition(|&b| !is_space(b))? + 1;
    let s = &bytes[first..last];
    if s.is_empty() {
        return None;
    }

    // Binary literals are handled before strtod by the C++ code.
    if s.len() > 2 && s[0] == b'0' && (s[1] == b'b' || s[1] == b'B') {
        let mut val: u64 = 0;
        for &c in &s[2..] {
            match c {
                b'0' | b'1' => val = (val << 1) | u64::from(c - b'0'),
                _ => return None,
            }
        }
        return Some(val as f64);
    }

    let text = std::str::from_utf8(s).ok()?;
    strtod(text)
}

/// A `strtod`-compatible parser over an already trimmed UTF-8 string.
fn strtod(text: &str) -> Option<f64> {
    let lower = text.to_ascii_lowercase();
    let (sign, body) = if let Some(rest) = lower.strip_prefix('-') {
        (-1.0, rest)
    } else if let Some(rest) = lower.strip_prefix('+') {
        (1.0, rest)
    } else {
        (1.0, lower.as_str())
    };
    if body == "inf" || body == "infinity" {
        return Some(sign * f64::INFINITY);
    }
    if body == "nan" || body.starts_with("nan(") {
        return Some(f64::NAN);
    }
    if body.starts_with("0x") {
        return parse_hex_float(body).map(|v| sign * v);
    }
    let v: f64 = body.parse().ok()?;
    // Rust's parser accepts "inf"/"NaN" already handled above; it rejects
    // empty or trailing garbage, matching the C++ endPtr check.
    Some(sign * v)
}

/// Parse a C99 hexadecimal float (`0x1.8p3`).
fn parse_hex_float(body: &str) -> Option<f64> {
    let rest = body.strip_prefix("0x")?;
    let (mantissa_text, exp) = match rest.find(['p', 'P']) {
        Some(pos) => (&rest[..pos], rest[pos + 1..].parse::<i32>().ok()?),
        None => (rest, 0),
    };
    let (int_part, frac_part) = match mantissa_text.find('.') {
        Some(pos) => (&mantissa_text[..pos], &mantissa_text[pos + 1..]),
        None => (mantissa_text, ""),
    };
    if int_part.is_empty() && frac_part.is_empty() {
        return None;
    }
    let mut value = 0.0f64;
    for c in int_part.chars() {
        value = value * 16.0 + c.to_digit(16)? as f64;
    }
    let mut scale = 1.0 / 16.0;
    for c in frac_part.chars() {
        value += c.to_digit(16)? as f64 * scale;
        scale /= 16.0;
    }
    Some(value * 2f64.powi(exp))
}

/// Convenience extension trait used by callers that need the `CallResult`
/// values only.
pub trait CallResultExt {
    /// Returned values, or an empty slice on failure.
    fn take_values(&mut self) -> Vec<Value>;
}

impl CallResultExt for CallResult {
    fn take_values(&mut self) -> Vec<Value> {
        std::mem::take(&mut self.values)
    }
}

/// Extension helpers over the shared signal type.
pub trait VmSignalExt {
    /// Convert a signal into the closest `RuntimeErrorSignal`.
    fn into_error(self) -> RuntimeErrorSignal;
}

impl VmSignalExt for VmSignal {
    fn into_error(self) -> RuntimeErrorSignal {
        match self {
            VmSignal::Error(e) => e,
            VmSignal::Yield(y) => RuntimeErrorSignal {
                err_val: Value::Nil,
                message: format!("unexpected yield of {} values", y.nresults),
                traceback: String::new(),
                level: 1,
            },
        }
    }
}
