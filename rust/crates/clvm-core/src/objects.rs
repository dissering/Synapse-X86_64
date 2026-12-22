//! Basic heap objects: strings, buffers and userdata.

use std::any::Any;
use std::mem::size_of;

use crate::gc::GcRef;

/// Interned string, mirroring `clvm::GCString`.
///
/// Luau strings are byte strings, so the payload is `Vec<u8>` rather than a
/// UTF-8 `String`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GCString {
    /// Raw bytes.
    pub data: Vec<u8>,
    /// FNV-1a hash (zero is remapped to one, like the C++ helper).
    pub hash: u32,
}

impl GCString {
    /// Build a string object.
    pub fn new(data: Vec<u8>, hash: u32) -> Self {
        Self { data, hash }
    }

    /// Accounted heap size.
    pub fn mem_size(&self) -> usize {
        size_of::<GCString>() + self.data.capacity()
    }
}

/// Byte buffer, mirroring `clvm::GCBuffer`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GCBuffer {
    /// Bytes.
    pub bytes: Vec<u8>,
}

impl GCBuffer {
    /// Allocate a zeroed buffer.
    pub fn new(len: usize) -> Self {
        Self {
            bytes: vec![0; len],
        }
    }

    /// Accounted heap size.
    pub fn mem_size(&self) -> usize {
        size_of::<GCBuffer>() + self.bytes.capacity()
    }
}

/// Payload owned by a userdata object.
///
/// The C++ object stores a `void*` plus a destructor. A safe Rust port cannot
/// hand out raw pointers, so the payload is either empty, owned bytes, or the
/// GC handle used by the VM's own ProtoProxy userdata.
#[derive(Debug)]
pub enum UserdataPayload {
    /// No payload (`newUserdata(nullptr, 0, tag)`).
    Empty,
    /// Owned bytes (`newUserdata(ptr, size)`).
    Bytes(Vec<u8>),
    /// A GC object reference (the VM's prototype proxy).
    Gc(GcRef),
}

impl UserdataPayload {
    /// Payload size in bytes.
    pub fn size(&self) -> usize {
        match self {
            UserdataPayload::Empty => 0,
            UserdataPayload::Bytes(b) => b.len(),
            UserdataPayload::Gc(_) => 0,
        }
    }
}

/// Userdata object, mirroring `clvm::USERDATA`.
#[derive(Debug)]
pub struct USERDATA {
    /// Owned payload.
    pub payload: UserdataPayload,
    /// Declared size used for accounting.
    pub size: usize,
    /// Application tag.
    pub tag: i32,
    /// Optional metatable.
    pub metatable: Option<GcRef>,
    /// First GC reference owned through the payload.
    pub gc_link1: Option<GcRef>,
    /// Second GC reference owned through the payload.
    pub gc_link2: Option<GcRef>,
}

impl USERDATA {
    /// Build a userdata with a payload.
    pub fn new(payload: UserdataPayload, size: usize, tag: i32) -> Self {
        Self {
            payload,
            size,
            tag,
            metatable: None,
            gc_link1: None,
            gc_link2: None,
        }
    }

    /// Accounted heap size.
    pub fn mem_size(&self) -> usize {
        size_of::<USERDATA>() + self.size
    }

    /// The payload viewed as any type, when it owns bytes.
    pub fn as_any(&self) -> Option<&dyn Any> {
        match &self.payload {
            UserdataPayload::Bytes(b) => Some(b),
            _ => None,
        }
    }
}
