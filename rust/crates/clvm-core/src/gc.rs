//! Garbage-collector handles, object kinds and object storage.

use crate::frame::GCCoroutine;
use crate::native::GCNative;
use crate::objects::{GCBuffer, GCString, USERDATA};
use crate::proto::GCProto;
use crate::table::GCTable;
use crate::upval::{GCClosure, GCUpval};

/// A generational handle into a [`crate::state::VMState`] heap.
///
/// The low 32 bits are the arena slot and the high 32 bits are the slot
/// generation. A handle from a collected object never resolves, which matches
/// the C++ `freedObjects` check without ever reusing a live identity.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct GcRef(pub(crate) u64);

impl GcRef {
    /// Build a handle from a slot index and generation.
    pub const fn new(index: u32, generation: u32) -> Self {
        Self(((generation as u64) << 32) | index as u64)
    }

    /// Arena slot index.
    pub const fn index(self) -> u32 {
        self.0 as u32
    }

    /// Slot generation.
    pub const fn generation(self) -> u32 {
        (self.0 >> 32) as u32
    }

    /// Raw 64-bit representation.
    pub const fn raw(self) -> u64 {
        self.0
    }
}

/// Kind of a heap object, mirroring `clvm::GCKind`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum GcKind {
    /// Interned string.
    String = 0,
    /// Table.
    Table,
    /// Function prototype.
    Proto,
    /// Upvalue cell.
    Upval,
    /// Closure.
    Closure,
    /// Native function.
    Native,
    /// Byte buffer.
    Buffer,
    /// Coroutine.
    Coroutine,
    /// Userdata.
    Userdata,
}

/// Collector color, mirroring `clvm::GCColor`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum GCColor {
    /// White for the even cycle.
    White0 = 0,
    /// White for the odd cycle.
    White1 = 1,
    /// Pending propagation.
    Gray = 2,
    /// Fully propagated.
    Black = 3,
    /// Permanently live.
    Fixed = 4,
}

/// Header shared by every heap object.
#[derive(Clone, Copy, Debug)]
pub struct GcHeader {
    /// Object kind.
    pub kind: GcKind,
    /// Collector color.
    pub color: GCColor,
    /// Mark bit for the current cycle.
    pub marked: bool,
    /// Next object in the intrusive all-objects list.
    pub next: Option<GcRef>,
    /// Accounted size in bytes.
    pub size: usize,
}

/// One allocated heap object.
#[derive(Debug)]
pub enum GcData {
    /// Interned string.
    String(GCString),
    /// Table.
    Table(GCTable),
    /// Function prototype.
    Proto(GCProto),
    /// Upvalue cell.
    Upval(GCUpval),
    /// Closure.
    Closure(GCClosure),
    /// Native function.
    Native(GCNative),
    /// Byte buffer.
    Buffer(GCBuffer),
    /// Coroutine.
    Coroutine(GCCoroutine),
    /// Userdata.
    Userdata(USERDATA),
}

impl GcData {
    /// Object kind of this payload.
    pub fn kind(&self) -> GcKind {
        match self {
            GcData::String(_) => GcKind::String,
            GcData::Table(_) => GcKind::Table,
            GcData::Proto(_) => GcKind::Proto,
            GcData::Upval(_) => GcKind::Upval,
            GcData::Closure(_) => GcKind::Closure,
            GcData::Native(_) => GcKind::Native,
            GcData::Buffer(_) => GcKind::Buffer,
            GcData::Coroutine(_) => GcKind::Coroutine,
            GcData::Userdata(_) => GcKind::Userdata,
        }
    }

    /// Accounted heap size, following the C++ `memSize()` formulas.
    pub fn mem_size(&self) -> usize {
        match self {
            GcData::String(s) => s.mem_size(),
            GcData::Table(t) => t.mem_size(),
            GcData::Proto(p) => p.mem_size(),
            GcData::Upval(u) => u.mem_size(),
            GcData::Closure(c) => c.mem_size(),
            GcData::Native(n) => n.mem_size(),
            GcData::Buffer(b) => b.mem_size(),
            GcData::Coroutine(c) => c.mem_size(),
            GcData::Userdata(u) => u.mem_size(),
        }
    }
}
