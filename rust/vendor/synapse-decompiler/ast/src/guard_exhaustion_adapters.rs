//! Preserve path-exclusive normal-exhaustion copies after a source `for`.
//!
//! The legacy structurer can represent a FORGLOOP as a normal Luau `for`,
//! but it historically emitted the CFG's normal-exhaustion adapter directly
//! after that loop.  A body-side `break` bypasses the adapter in the CFG, so
//! an unconditional copy can overwrite the value selected by the break path.
//! The old implementation tried to recognize that shape from an untyped AST.
//! Because ordinary source statements have the same shape, the compatibility
//! entry point below is intentionally disabled; only CFG-backed provenance may
//! make an adapter exhaustion-only.

use crate::Block;

/// Legacy AST output does not carry the CFG edge identity needed to prove that
/// a post-loop copy belongs exclusively to the normal-exhaustion port.  In
/// particular, `ForOrigin` and historical `= nil` seeds also occur on ordinary
/// source-visible paths.  Keep this compatibility entry point, but leave the
/// AST untouched until an explicit `ExhaustionAdapterPlan` is attached by the
/// structurer.
pub fn guard_generic_for_adapters(_block: &mut Block, _allow_legacy_heuristic: bool) {
    // Intentionally disabled: see the proof obligation above.
}

