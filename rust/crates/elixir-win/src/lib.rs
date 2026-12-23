                                                     
#![allow(non_snake_case, non_camel_case_types, non_upper_case_globals)]
#![allow(clippy::missing_safety_doc)]
// Thin Win32 shims take raw handles and buffers; the caller owns pointer validity.
#![allow(clippy::not_unsafe_ptr_arg_deref)]

pub mod guard;
pub mod k32;
pub mod ntdll;
pub mod psapi;
pub mod types;
pub mod user32;
