//! RobloxBridge: a CLVM-hosted Roblox environment.
//!
//! The crate mirrors the C++ `RobloxBridge` library on top of the Rust CLVM
//! port: a virtual instance tree, reflection variants, signals, a task
//! scheduler, Drawing hooks, script threads and optional Windows process
//! attachment. The pinned 2.750.0.2046 layout mirror lives in [`pinned`].

pub mod bridge;
pub mod error;
pub mod instance;
pub mod memory;
pub mod pinned;
pub mod signal;
pub mod variant;

mod drawing;
mod lua_api;
mod runtime;

pub use bridge::{Bridge, BridgeMode, DrawingManager, Scheduler, ScriptResult};
pub use error::{Error, Result};
pub use instance::Instance;
pub use memory::ProcessMemory;
pub use signal::{Connection, Signal};
pub use variant::{variant_kind_name, ReflectionVariant, VariantKind, VariantObjectCodec};
