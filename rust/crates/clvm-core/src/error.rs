//! Error and signal values shared by the compiler and the VM.

use std::fmt;

use crate::value::Value;

/// Compilation failure, mirroring `clvm::CompileException`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompileError {
    /// Chunk name the error belongs to.
    pub chunk: String,
    /// One-based source line.
    pub line: i32,
    /// Human-readable message.
    pub message: String,
}

impl CompileError {
    /// Build an error.
    pub fn new(chunk: impl Into<String>, line: i32, message: impl Into<String>) -> Self {
        Self {
            chunk: chunk.into(),
            line,
            message: message.into(),
        }
    }
}

impl fmt::Display for CompileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}: {}", self.chunk, self.line, self.message)
    }
}

impl std::error::Error for CompileError {}

/// Yield transfer signal, mirroring `clvm::RuntimeYieldSignal`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RuntimeYieldSignal {
    /// Number of values transferred to the resumer.
    pub nresults: i32,
}

/// Runtime error payload, mirroring `clvm::RuntimeErrorSignal`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RuntimeErrorSignal {
    /// Error object handed to `pcall`.
    pub err_val: Value,
    /// Human-readable message.
    pub message: String,
    /// Traceback captured at raise time.
    pub traceback: String,
    /// Stack level used when building the traceback.
    pub level: i32,
}

impl RuntimeErrorSignal {
    /// Build an error from a message and a value.
    pub fn new(message: impl Into<String>, err_val: Value) -> Self {
        Self {
            err_val,
            message: message.into(),
            traceback: String::new(),
            level: 1,
        }
    }
}

impl fmt::Display for RuntimeErrorSignal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

/// Unified non-local exit of the VM: a runtime error or a coroutine yield.
///
/// The C++ runtime uses two exception types for these; a Rust port carries
/// them as `Result` error values instead.
#[derive(Clone, Debug, PartialEq)]
pub enum VmSignal {
    /// A runtime error.
    Error(RuntimeErrorSignal),
    /// A coroutine yield in flight.
    Yield(RuntimeYieldSignal),
}

impl From<RuntimeErrorSignal> for VmSignal {
    fn from(value: RuntimeErrorSignal) -> Self {
        VmSignal::Error(value)
    }
}

impl From<RuntimeYieldSignal> for VmSignal {
    fn from(value: RuntimeYieldSignal) -> Self {
        VmSignal::Yield(value)
    }
}

impl fmt::Display for VmSignal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            VmSignal::Error(e) => write!(f, "{e}"),
            VmSignal::Yield(_) => f.write_str("yield"),
        }
    }
}

/// Outcome of running a chunk or calling a function, mirroring `clvm::CallResult`.
#[derive(Clone, Debug)]
pub struct CallResult {
    /// False when the call raised.
    pub ok: bool,
    /// True when the call yielded.
    pub yielded: bool,
    /// Returned values.
    pub values: Vec<Value>,
    /// Error object when `ok` is false.
    pub error_value: Value,
    /// Error message when `ok` is false.
    pub error_message: String,
    /// Traceback when `ok` is false.
    pub traceback: String,
}

impl Default for CallResult {
    fn default() -> Self {
        Self {
            ok: true,
            yielded: false,
            values: Vec::new(),
            error_value: Value::Nil,
            error_message: String::new(),
            traceback: String::new(),
        }
    }
}

impl CallResult {
    /// A successful result carrying the given values.
    pub fn success(values: Vec<Value>) -> Self {
        Self {
            values,
            ..Self::default()
        }
    }

    /// A failed result.
    pub fn failure(
        message: impl Into<String>,
        error_value: Value,
        traceback: impl Into<String>,
    ) -> Self {
        Self {
            ok: false,
            yielded: false,
            values: Vec::new(),
            error_value,
            error_message: message.into(),
            traceback: traceback.into(),
        }
    }
}
