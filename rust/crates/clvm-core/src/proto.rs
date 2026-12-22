//! Function prototypes, mirroring `clvm::GCProto`.

use std::mem::size_of;

use crate::gc::GcRef;
use crate::opcode::Instruction;
use crate::value::Value;

/// Upvalue descriptor, mirroring `clvm::UpvalDesc`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UpvalDesc {
    /// Source name.
    pub name: String,
    /// True when the upvalue captures a stack register of the parent.
    pub in_stack: bool,
    /// Register or parent upvalue index.
    pub index: i32,
}

/// Local variable debug record, mirroring `clvm::LocalDebugInfo`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LocalDebugInfo {
    /// Source name.
    pub name: String,
    /// Register.
    pub reg: i32,
    /// First pc where the local is live.
    pub start_pc: i32,
    /// One past the last pc where the local is live.
    pub end_pc: i32,
}

/// A function prototype, mirroring `clvm::GCProto`.
#[derive(Clone, Debug, Default)]
pub struct GCProto {
    /// Instructions.
    pub code: Vec<Instruction>,
    /// Constants.
    pub k: Vec<Value>,
    /// Nested prototypes.
    pub protos: Vec<GcRef>,
    /// Upvalue descriptors.
    pub upvals: Vec<UpvalDesc>,
    /// Local debug records.
    pub debug_locals: Vec<LocalDebugInfo>,
    /// Function name for diagnostics.
    pub debug_name: String,
    /// Chunk that produced this prototype.
    pub source_name: String,
    /// Defining line.
    pub line_defined: i32,
    /// Declared parameter count.
    pub num_params: i32,
    /// Maximum register slots.
    pub max_stack_size: i32,
    /// True when the function accepts varargs.
    pub is_vararg: bool,
}

impl GCProto {
    /// An empty prototype with the C++ defaults (`lineDefined = 1`,
    /// `maxStackSize = 2`).
    pub fn new() -> Self {
        Self {
            line_defined: 1,
            max_stack_size: 2,
            ..Self::default()
        }
    }

    /// Accounted heap size, following the C++ `memSize()` formula.
    pub fn mem_size(&self) -> usize {
        size_of::<GCProto>()
            + self.code.capacity() * size_of::<Instruction>()
            + self.k.capacity() * size_of::<Value>()
            + self.protos.capacity() * size_of::<GcRef>()
            + self.upvals.capacity() * size_of::<UpvalDesc>()
    }
}
