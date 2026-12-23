//! Test support for the offline Luau harness.
//!
//! The harness cases used to be tracked as `.lua` files. They now live here as
//! Rust string constants and are materialized into `.build/generated-cases/`
//! when the tests run, so the repository carries no Lua sources.
//!
//! [`cases`] owns the corpus; [`theme_merge`] is the Rust port of the retired
//! C# `tests/theme-merge` helper that proves `editor.html` marker migration.

pub mod cases;
pub mod theme_merge;
