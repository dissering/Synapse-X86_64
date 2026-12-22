#![allow(dead_code)]
mod deserializer;
mod instruction;
mod lifter;
mod metadata_index;
mod op_code;
mod source_recovery;
mod value_provenance;
mod capture_effects;
mod bytecode_validate;
mod builtins;
mod reconstruction_candidates;
pub mod profile;
pub mod stats;
pub mod upvalue_analysis;

use ast::{
    Traverse,
    flatten_guards::flatten_guards,
    local_declarations::LocalDeclarer,
    name_locals::{NameLocalOptions, name_locals_with_evidence},
    link_upvalues::link_upvalues,
    simplify_gotos::{hoist_locals_for_gotos, simplify_gotos},
};

use by_address::ByAddress;
use cfg::{
    function::Function,
    ssa::{
        self,
        structuring::{structure_conditionals_with_changes, structure_jumps},
    },
};
use ast::FxIndexMap as IndexMap;

use lifter::Lifter;

//use cfg_ir::{dot, function::Function, ssa};
use parking_lot::Mutex;

use rustc_hash::{FxHashMap, FxHashSet};
use triomphe::Arc;

use std::{collections::BTreeMap, sync::Once};

use deserializer::bytecode::Bytecode;

pub const DONT_REUSE_VAR: u32 = 1 << 0;
pub const NO_SYNTH_HELPERS: u32 = 1 << 1;
pub const ASSUME_NO_NAN: u32 = 1 << 2;
/// Preserve the strict no-synthetic-dispatcher policy across public option
/// transports (batch headers, web/worker flags, and cached artifacts).
pub const STRICT_NO_SYNTHETIC_CONTROL: u32 = 1 << 3;
/// Detailed SSA/storage lineage in artifact APIs; no effect on emitted source.
pub const EMIT_BINDING_PROVENANCE: u32 = 1 << 4;
/// Opt-in arithmetic loop synthesis; does not establish original source structure.
pub const SYNTHESIZE_ARITHMETIC_LOOPS: u32 = 1 << 5;
pub const COMPACT_ANNOTATIONS: u32 = 1 << 6;
/// `--style compact`: scalar selects as if-expressions instead of statements.
pub const COMPACT_STYLE: u32 = 1 << 7;
/// Write folded library constants through Roblox's standard libraries.
pub const ASSUME_STANDARD_LIBRARIES: u32 = 1 << 8;

#[doc(hidden)]
pub use ast::prof;
macro_rules! ptime {
    ($c:ident) => {
        let _t = crate::prof::Timer::new(&crate::prof::$c);
        let _profile_span = ast::telemetry::Span::new(stringify!($c));
    };
}
// ---- END TEMPORARY PROFILING ----

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct DecompileOptions {
    pub dont_reuse_var: bool,
    pub no_synth_helpers: bool,
    pub assume_no_nan: bool,
    pub control_flow_policy: ControlFlowOutputPolicy,
    /// Opt-in detailed lineage, produced only by artifact/analysis APIs.
    pub emit_binding_provenance: bool,
    /// Experimental equivalent loop presentation; disabled by default.
    pub synthesize_arithmetic_loops: bool,
    /// Short source labels; full emitter annotation text stays in provenance.
    pub compact_annotations: bool,
    /// Opt-in presentation: write a scalar select as `if c then a else b`
    /// instead of the default branch statements (ROADMAP V2 §1).
    pub compact_style: bool,
    /// Opt-in: write folded constants as `math.pi`, `math.huge` and
    /// `Vector3.new(...)`. The exact default does not look anything up in the
    /// environment, which another script may replace at run time.
    pub assume_standard_libraries: bool,
}

/// Controls whether the certified CFG dispatcher is an acceptable output
/// representation when source-shaped structuring cannot prove a graph safe.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ControlFlowOutputPolicy {
    /// Permit the semantics-preserving state-machine fallback.
    #[default]
    AllowCertifiedDispatcher,
    /// Fail closed instead of returning synthetic control-flow scaffolding.
    StrictNoSyntheticControl,
}

impl DecompileOptions {
    pub fn from_flag_bits(bits: u32) -> Option<Self> {
        if bits & !(DONT_REUSE_VAR | NO_SYNTH_HELPERS | ASSUME_NO_NAN | STRICT_NO_SYNTHETIC_CONTROL | EMIT_BINDING_PROVENANCE | SYNTHESIZE_ARITHMETIC_LOOPS | COMPACT_ANNOTATIONS | COMPACT_STYLE | ASSUME_STANDARD_LIBRARIES)
            != 0
        {
            return None;
        }
        Some(Self {
            dont_reuse_var: bits & DONT_REUSE_VAR != 0,
            no_synth_helpers: bits & NO_SYNTH_HELPERS != 0,
            assume_no_nan: bits & ASSUME_NO_NAN != 0,
            emit_binding_provenance: bits & EMIT_BINDING_PROVENANCE != 0,
            synthesize_arithmetic_loops: bits & SYNTHESIZE_ARITHMETIC_LOOPS != 0,
            compact_annotations: bits & COMPACT_ANNOTATIONS != 0,
            compact_style: bits & COMPACT_STYLE != 0,
            assume_standard_libraries: bits & ASSUME_STANDARD_LIBRARIES != 0,
            control_flow_policy: if bits & STRICT_NO_SYNTHETIC_CONTROL != 0 {
                ControlFlowOutputPolicy::StrictNoSyntheticControl
            } else {
                ControlFlowOutputPolicy::AllowCertifiedDispatcher
            },
        })
    }

    pub fn bits(self) -> u32 {
        u32::from(self.dont_reuse_var) * DONT_REUSE_VAR
            | u32::from(self.no_synth_helpers) * NO_SYNTH_HELPERS
            | u32::from(self.assume_no_nan) * ASSUME_NO_NAN
            | u32::from(self.emit_binding_provenance) * EMIT_BINDING_PROVENANCE
            | u32::from(self.synthesize_arithmetic_loops) * SYNTHESIZE_ARITHMETIC_LOOPS
            | u32::from(self.compact_annotations) * COMPACT_ANNOTATIONS
            | u32::from(self.compact_style) * COMPACT_STYLE
            | u32::from(self.assume_standard_libraries) * ASSUME_STANDARD_LIBRARIES
            | u32::from(
                self.control_flow_policy == ControlFlowOutputPolicy::StrictNoSyntheticControl,
            ) * STRICT_NO_SYNTHETIC_CONTROL
    }

    pub fn union(self, other: Self) -> Self {
        Self {
            dont_reuse_var: self.dont_reuse_var || other.dont_reuse_var,
            no_synth_helpers: self.no_synth_helpers || other.no_synth_helpers,
            assume_no_nan: self.assume_no_nan || other.assume_no_nan,
            emit_binding_provenance: self.emit_binding_provenance || other.emit_binding_provenance,
            synthesize_arithmetic_loops: self.synthesize_arithmetic_loops || other.synthesize_arithmetic_loops,
            compact_annotations: self.compact_annotations || other.compact_annotations,
            compact_style: self.compact_style || other.compact_style,
            assume_standard_libraries: self.assume_standard_libraries || other.assume_standard_libraries,
            control_flow_policy: if self.control_flow_policy
                == ControlFlowOutputPolicy::StrictNoSyntheticControl
                || other.control_flow_policy == ControlFlowOutputPolicy::StrictNoSyntheticControl
            {
                ControlFlowOutputPolicy::StrictNoSyntheticControl
            } else {
                ControlFlowOutputPolicy::AllowCertifiedDispatcher
            },
        }
    }
}

/// The globals the chunk assigns (SETGLOBAL) and whether it names getfenv or
/// setfenv: what decides if a library fetch can run script code.
fn chunk_globals(chunk: &deserializer::chunk::Chunk) -> ast::ChunkGlobals {
    use op_code::OpCode::{LOP_GETGLOBAL, LOP_GETIMPORT, LOP_SETGLOBAL};
    let mut written = FxHashSet::default();
    let mut unspellable = false;
    for function in &chunk.functions {
        let name = |constant: u32| match function.constants.get(constant as usize) {
            Some(deserializer::constant::Constant::String(index)) => {
                index.checked_sub(1).and_then(|index| chunk.string_table.get(index)).copied()
            }
            _ => None,
        };
        for instruction in &function.instructions {
            let global = match *instruction {
                instruction::Instruction::BC { op_code: op_code @ (LOP_GETGLOBAL | LOP_SETGLOBAL), aux, .. } => {
                    name(aux).map(|global| (op_code == LOP_SETGLOBAL, global))
                }
                // The import path's first name is the global.
                instruction::Instruction::AD { op_code: LOP_GETIMPORT, aux, .. } => {
                    name((aux >> 20) & 1023).map(|global| (false, global))
                }
                _ => None,
            };
            let Some((assigned, global)) = global else { continue };
            unspellable |= !std::str::from_utf8(global).is_ok_and(ast::valid_source_name);
            if assigned {
                written.insert(global.to_vec());
            }
        }
    }
    ast::ChunkGlobals {
        dynamic_environment: chunk.string_table.iter().any(|string| *string == b"getfenv" || *string == b"setfenv"),
        written,
        unspellable,
    }
}

/// Whether some function's code names getfenv or setfenv, as a global or a
/// key (`_G.setfenv`): a constant, unlike a local's debug name.
fn code_names_environment_function(chunk: &deserializer::chunk::Chunk) -> bool {
    chunk.functions.iter().flat_map(|function| &function.constants).any(|constant| match *constant {
        deserializer::constant::Constant::String(index) => index
            .checked_sub(1)
            .and_then(|index| chunk.string_table.get(index))
            .is_some_and(|name| *name == b"getfenv" || *name == b"setfenv"),
        _ => false,
    })
}

/// The import path a FASTCALL at `pc` calls when it falls back: the
/// GETIMPORT that loads the function its CALL (`skip` past it) calls.
fn fallback_import(instructions: &[instruction::Instruction], pc: usize, skip: usize) -> Option<u32> {
    use crate::{instruction::Instruction, op_code::OpCode};
    let call = pc + 1 + skip;
    let Some(&Instruction::BC { op_code: OpCode::LOP_CALL | OpCode::LOP_CALLFB, a: base, .. }) = instructions.get(call)
    else {
        return None;
    };
    let mut at = pc + 1;
    let mut import = None;
    while at < call {
        let instruction = instructions.get(at)?;
        if let &Instruction::AD { op_code: OpCode::LOP_GETIMPORT, a, aux, .. } = instruction
            && a == base
        {
            import = Some(aux);
        }
        let (Instruction::BC { op_code, .. } | Instruction::AD { op_code, .. } | Instruction::E { op_code, .. }) =
            *instruction;
        at += if op_code.has_aux() { 2 } else { 1 };
    }
    import
}

/// The names an import id (GETIMPORT's AUX) reads, outermost first: the
/// first `count` of the array.
fn import_names<'a>(aux: u32, string: &impl Fn(u32) -> Option<&'a [u8]>) -> Option<([&'a [u8]; 3], usize)> {
    let ids = [(aux >> 20) & 1023, (aux >> 10) & 1023, aux & 1023];
    let count = ((aux >> 30) as usize).min(3);
    let mut names = [&[][..]; 3];
    for (name, &id) in names.iter_mut().zip(&ids[..count]) {
        *name = string(id)?;
    }
    Some((names, count))
}

/// The function a register holds for a generic loop to be prepared over.
#[derive(Clone, Copy)]
enum Generator {
    Unknown,
    /// GETIMPORT: the import word.
    Import(u32),
    /// GETGLOBAL: the constant naming the global.
    Global(u32),
}

/// The pcs a jump, a loop or a fast call's skip can land on: where facts
/// gathered in straight-line code stop holding.
fn jump_targets(instructions: &[instruction::Instruction]) -> Vec<bool> {
    use crate::{instruction::Instruction, op_code::OpCode::*};
    let mut targets = vec![false; instructions.len()];
    let mut mark = |pc: usize, offset: i64| {
        if let Ok(target) = usize::try_from(pc as i64 + 1 + offset)
            && let Some(slot) = targets.get_mut(target)
        {
            *slot = true;
        }
    };
    for (pc, instruction) in instructions.iter().enumerate() {
        match *instruction {
            Instruction::AD {
                op_code:
                    LOP_JUMP | LOP_JUMPBACK | LOP_JUMPIF | LOP_JUMPIFNOT | LOP_JUMPIFEQ | LOP_JUMPIFLE | LOP_JUMPIFLT
                    | LOP_JUMPIFNOTEQ | LOP_JUMPIFNOTLE | LOP_JUMPIFNOTLT | LOP_FORNPREP | LOP_FORNLOOP | LOP_FORGLOOP
                    | LOP_FORGPREP_INEXT | LOP_FORGPREP_NEXT | LOP_FORGPREP | LOP_JUMPXEQKNIL | LOP_JUMPXEQKB
                    | LOP_JUMPXEQKN | LOP_JUMPXEQKS | LOP_CMPPROTO,
                d,
                ..
            } => mark(pc, d.into()),
            Instruction::E { op_code: LOP_JUMPX, e } => mark(pc, e.into()),
            Instruction::BC {
                op_code:
                    LOP_LOADB | LOP_FASTCALL | LOP_FASTCALL1 | LOP_FASTCALL2 | LOP_FASTCALL2K | LOP_FASTCALL3 | LOP_FASTPCALL,
                c,
                ..
            } if c != 0 => mark(pc, c.into()),
            _ => {}
        }
    }
    targets
}

/// Updates `generators` for the registers `instruction` writes. A loaded
/// import or global survives the CALL in its own register, whose results are
/// the loop's generator triple (`pairs(t)` calls `pairs`); every other write
/// forgets what the register held. Writes this cannot bound forget all.
fn track_generators(generators: &mut [Generator; 256], instruction: &instruction::Instruction) {
    use crate::{instruction::Instruction, op_code::OpCode::*};
    let mut forget = |from: usize, to: usize| {
        for generator in generators.iter_mut().take(to).skip(from) {
            *generator = Generator::Unknown;
        }
    };
    match *instruction {
        Instruction::AD { op_code: LOP_GETIMPORT, a, aux, .. } => generators[usize::from(a)] = Generator::Import(aux),
        Instruction::BC { op_code: LOP_GETGLOBAL, a, aux, .. } => generators[usize::from(a)] = Generator::Global(aux),
        // Results land in A..A+C-2, all registers from A for a multiple return.
        Instruction::BC { op_code: LOP_CALL, a, c, .. } => {
            let a = usize::from(a);
            forget(a + 1, if c == 0 { 256 } else { a + usize::from(c) - 1 });
        }
        Instruction::BC { op_code: LOP_GETVARARGS, a, b, .. } => {
            let a = usize::from(a);
            forget(a, if b == 0 { 256 } else { a + usize::from(b) - 1 });
        }
        Instruction::BC { op_code: LOP_NAMECALL | LOP_NAMECALLUDATA, a, .. } => forget(usize::from(a), usize::from(a) + 2),
        Instruction::AD { op_code: LOP_FORNPREP | LOP_FORNLOOP | LOP_FORGPREP | LOP_FORGPREP_INEXT | LOP_FORGPREP_NEXT, a, .. } => {
            forget(usize::from(a), usize::from(a) + 3)
        }
        Instruction::AD { op_code: LOP_FORGLOOP, a, .. } => forget(usize::from(a) + 2, 256),
        // Writes nothing: stores, jumps, returns, captures, fast-call guards
        // (their results land through the CALL that follows) and markers.
        Instruction::BC {
            op_code:
                LOP_NOP | LOP_BREAK | LOP_SETGLOBAL | LOP_SETUPVAL | LOP_CLOSEUPVALS | LOP_SETTABLE | LOP_SETTABLEKS
                | LOP_SETTABLEN | LOP_SETUDATAKS | LOP_RETURN | LOP_SETLIST | LOP_CAPTURE | LOP_PREPVARARGS | LOP_FASTCALL
                | LOP_FASTCALL1 | LOP_FASTCALL2 | LOP_FASTCALL2K | LOP_FASTCALL3 | LOP_FASTPCALL,
            ..
        }
        | Instruction::AD {
            op_code:
                LOP_JUMP | LOP_JUMPBACK | LOP_JUMPIF | LOP_JUMPIFNOT | LOP_JUMPIFEQ | LOP_JUMPIFLE | LOP_JUMPIFLT
                | LOP_JUMPIFNOTEQ | LOP_JUMPIFNOTLE | LOP_JUMPIFNOTLT | LOP_JUMPXEQKNIL | LOP_JUMPXEQKB | LOP_JUMPXEQKN
                | LOP_JUMPXEQKS,
            ..
        }
        | Instruction::E { .. } => {}
        // Calls and members whose writes are not bounded here.
        Instruction::BC { op_code: LOP_CALLFB | LOP_NATIVECALL | LOP_NEWCLASSMEMBER, .. }
        | Instruction::AD { op_code: LOP_CMPPROTO, .. } => forget(0, 256),
        // Every other instruction writes its A register only.
        Instruction::BC { a, .. } | Instruction::AD { a, .. } => forget(usize::from(a), usize::from(a) + 1),
    }
}

/// Whether import `names` spell the dotted `path`.
fn names_path(names: &[&[u8]], path: &str) -> bool {
    path.split('.').map(str::as_bytes).eq(names.iter().copied())
}

/// Import `names` as the dotted path source writes.
fn dotted(names: &[&[u8]]) -> String {
    names.iter().map(|name| String::from_utf8_lossy(name)).collect::<Vec<_>>().join(".")
}

/// Libraries whose folded constants compile back unchanged from their library
/// spelling: the chunk never writes the global and never names getfenv or
/// setfenv, exactly the conditions under which the compiler folds them.
/// Per prototype, the upvalue slots its code never reads, writes or passes
/// on (GETUPVAL, SETUPVAL, CAPTURE UPVAL): captures of a constant whose
/// every read Luau folded, which only `-O1` and above do
/// ([`ast::folded_captures`]). Most chunks have none.
fn folded_capture_slots(chunk: &deserializer::chunk::Chunk) -> ast::folded_captures::FoldedSlots {
    use instruction::Instruction::BC;
    use op_code::OpCode::{LOP_CAPTURE, LOP_GETUPVAL, LOP_SETUPVAL};
    let mut folded = ast::folded_captures::FoldedSlots::default();
    for (index, function) in chunk.functions.iter().enumerate() {
        if function.num_upvalues == 0 {
            continue;
        }
        let mut touched = [0u64; 4];
        for instruction in &function.instructions {
            if let BC { op_code: LOP_GETUPVAL | LOP_SETUPVAL, b: slot, .. } | BC { op_code: LOP_CAPTURE, a: 2, b: slot, .. } =
                *instruction
            {
                touched[usize::from(slot) / 64] |= 1 << (slot % 64);
            }
        }
        let slots = (0..function.num_upvalues).filter(|&slot| touched[usize::from(slot) / 64] & (1 << (slot % 64)) == 0).collect::<Vec<_>>();
        if !slots.is_empty() {
            folded.insert(index, slots);
        }
    }
    folded
}

/// Whether some NEWCLOSURE literal of the chunk may print as one Luau
/// shares, which `fresh_closures` keeps new; most chunks have none, and the
/// walk is skipped. The chunk must be compiled at `-O1` or above (some
/// capture folded: `optimized`, or an instruction only `-O1` emits:
/// [`emitted_from_o1`]), and some NEWCLOSURE must capture nothing by
/// reference and only values that may print as a constant, a top-level
/// local or a literal ([`capture_may_print_shared`]). A literal capturing a
/// parameter or a computed value never prints shared.
fn may_print_shared_fresh_closures(chunk: &deserializer::chunk::Chunk, optimized: bool) -> bool {
    use instruction::Instruction::AD;
    use op_code::OpCode::{LOP_DUPCLOSURE, LOP_NEWCLOSURE};
    let functions = &chunk.functions;
    if !optimized && !functions.iter().any(|function| function.instructions.iter().any(emitted_from_o1)) {
        return false;
    }
    // The closure instructions making each prototype: (function, pc).
    let mut creators = vec![Vec::new(); functions.len()];
    let mut fresh = Vec::new();
    for (index, function) in functions.iter().enumerate() {
        for (pc, instruction) in function.instructions.iter().enumerate() {
            let child = match *instruction {
                AD { op_code: LOP_NEWCLOSURE, d, .. } => function.functions.get(d as usize).copied(),
                AD { op_code: LOP_DUPCLOSURE, d, .. } => match function.constants.get(d as usize) {
                    Some(&deserializer::constant::Constant::Closure(child)) => Some(child),
                    _ => None,
                },
                _ => None,
            };
            let Some(child) = child.filter(|&child| child < functions.len()) else { continue };
            creators[child].push((index, pc));
            if matches!(instruction, AD { op_code: LOP_NEWCLOSURE, .. }) && functions[child].num_upvalues > 0 {
                fresh.push((index, pc, functions[child].num_upvalues));
            }
        }
    }
    fresh.iter().any(|&(function, pc, upvalues)| {
        (0..upvalues).all(|upvalue| capture_may_print_shared(chunk, &creators, function, pc, upvalue, 0))
    })
}

/// An instruction Luau emits only from `-O1` on (or under `@native` /
/// `--!native`, which optimize too): a shared closure (DUPCLOSURE), an
/// import (`canImport`), a builtin call (`analyzeBuiltins`), and the
/// constant-operand arithmetic and comparisons that need constant analysis.
/// At `-O0` every constant is loaded into a register first (`LOADK`; even
/// `LOADN` appears there, as a `for` loop's implicit step). A chunk without
/// DUPCLOSURE is still `-O1` code when its closures happen to capture
/// values that are never shared.
fn emitted_from_o1(instruction: &instruction::Instruction) -> bool {
    use instruction::Instruction::{AD, BC, E};
    use op_code::OpCode::*;
    let (BC { op_code, .. } | AD { op_code, .. } | E { op_code, .. }) = *instruction;
    matches!(
        op_code,
        LOP_DUPCLOSURE
            | LOP_GETIMPORT
            | LOP_FASTCALL
            | LOP_FASTCALL1
            | LOP_FASTCALL2
            | LOP_FASTCALL2K
            | LOP_FASTCALL3
            | LOP_FASTPCALL
            | LOP_ADDK
            | LOP_SUBK
            | LOP_MULK
            | LOP_DIVK
            | LOP_MODK
            | LOP_POWK
            | LOP_IDIVK
            | LOP_SUBRK
            | LOP_DIVRK
            | LOP_ANDK
            | LOP_ORK
            | LOP_JUMPXEQKNIL
            | LOP_JUMPXEQKB
            | LOP_JUMPXEQKN
            | LOP_JUMPXEQKS
    )
}

/// Whether the `upvalue`th capture of the closure made at `pc` of `function`
/// may print as a local Luau shares a literal over. By value: in the main
/// function any register (a top-level local); elsewhere one whose last write
/// before the closure, in code order, loads a constant, moves a register,
/// reads an upvalue or makes a closure, or a register no instruction wrote
/// that is no parameter. Through an upvalue: as some instruction making
/// `function` captured it. By reference: never (the local is written).
fn capture_may_print_shared(
    chunk: &deserializer::chunk::Chunk,
    creators: &[Vec<(usize, usize)>],
    function: usize,
    pc: usize,
    upvalue: u8,
    depth: usize,
) -> bool {
    use instruction::Instruction::{AD, BC};
    use op_code::OpCode::*;
    let code = &chunk.functions[function];
    let Some(&BC { op_code: LOP_CAPTURE, a: kind, b: source, .. }) = code.instructions.get(pc + 1 + upvalue as usize) else {
        return true;
    };
    match kind {
        0 if function == chunk.main => true,
        0 => {
            for instruction in code.instructions[..pc].iter().rev() {
                let (op_code, a) = match *instruction {
                    BC { op_code, a, .. } | AD { op_code, a, .. } => (op_code, a),
                    _ => continue,
                };
                // Instructions whose A operand is the one register they write;
                // another writer only makes the answer more permissive.
                let maybe = match op_code {
                    LOP_LOADNIL | LOP_LOADB | LOP_LOADN | LOP_LOADK | LOP_LOADKX | LOP_MOVE | LOP_GETUPVAL
                    | LOP_NEWCLOSURE | LOP_DUPCLOSURE => true,
                    LOP_GETGLOBAL | LOP_GETIMPORT | LOP_GETTABLE | LOP_GETTABLEKS | LOP_GETTABLEN | LOP_GETUDATAKS
                    | LOP_NAMECALL | LOP_NAMECALLUDATA | LOP_CALL | LOP_ADD | LOP_SUB | LOP_MUL | LOP_DIV | LOP_MOD
                    | LOP_POW | LOP_IDIV | LOP_ADDK | LOP_SUBK | LOP_MULK | LOP_DIVK | LOP_MODK | LOP_POWK | LOP_IDIVK
                    | LOP_SUBRK | LOP_DIVRK | LOP_AND | LOP_OR | LOP_ANDK | LOP_ORK | LOP_CONCAT | LOP_NOT | LOP_MINUS
                    | LOP_LENGTH | LOP_NEWTABLE | LOP_DUPTABLE | LOP_GETVARARGS => false,
                    _ => continue,
                };
                if a == source {
                    return maybe;
                }
            }
            source >= code.num_parameters
        }
        2 => {
            depth >= 8
                || creators[function].is_empty()
                || creators[function]
                    .iter()
                    .any(|&(parent, made)| capture_may_print_shared(chunk, creators, parent, made, source, depth + 1))
        }
        _ => false,
    }
}

/// Roblox's readonly constructor can spell constants directly. A generic
/// FASTCALL proves compiler configuration, not an immutable runtime binding.
fn vector_spelling(globals: &ast::ChunkGlobals, roblox_client: bool) -> ast::materialize_vectors::VectorSpelling {
    use ast::materialize_vectors::VectorSpelling;
    if roblox_client && !globals.dynamic_environment && !globals.unspellable
        && !globals.written.contains(b"Vector3".as_slice())
    { VectorSpelling::Vector3New } else { VectorSpelling::Snapshot }
}

fn pristine_libraries(globals: &ast::ChunkGlobals) -> ast::library_constants::Libraries {
    if globals.dynamic_environment {
        return Default::default();
    }
    let written = |name: &[u8]| globals.written.contains(name);
    ast::library_constants::Libraries { math: !written(b"math"), vector3: !written(b"Vector3") }
}

// NOTE: the `#[global_allocator]` (mimalloc by default, dhat under the
// `dhat-heap` feature) lives in the BINARY crate root (`main.rs`), NOT here. A
// `#[global_allocator]` in this library would be inherited by every downstream
// consumer — including `web-server` (which the report wants on the system
// allocator) and, fatally, the `luau-worker` wasm32 cdylib, whose build cannot
// compile mimalloc's C source. Keeping the allocator choice in the binaries
// leaves the library target-agnostic.

/// Install a process-global quiet panic hook exactly once.
///
/// The decompiler intentionally panics on a small fraction of functions and
/// catches them with `catch_unwind`; the default hook would spam stderr with a
/// "thread panicked" line per caught panic. Installing one silent hook up front
/// (before any parallel region) both suppresses that noise and avoids the data
/// race that per-call `set_hook`/`take_hook` would otherwise create across the
/// rayon threads of the `decompile-folder` driver.
pub fn install_quiet_panic_hook() {
    static QUIET_HOOK: Once = Once::new();
    QUIET_HOOK.call_once(|| std::panic::set_hook(Box::new(|_| {})));
}

/// The stack of every thread that decompiles (reserved address space; pages
/// are committed only as they are used). Each `elseif` nests the next `if` in
/// the previous `else`, and the passes recurse once per level: a 1 MiB main
/// thread overflowed at about 250 arms and a 2 MiB worker at about 500, where
/// Luau compiles chains of a thousand. A stack overflow aborts the process past
/// any `catch_unwind`: a whole `decompile-folder` run, or the web-server.
pub const DECOMPILE_STACK_BYTES: usize = 256 << 20;

/// Build rayon's global pool (`threads == 0`: one thread per logical CPU)
/// with [`DECOMPILE_STACK_BYTES`] stacks. Call it before the first parallel
/// call; it fails when the pool already exists.
pub fn configure_thread_pool(threads: usize) -> Result<(), rayon::ThreadPoolBuildError> {
    let mut builder = rayon::ThreadPoolBuilder::new().stack_size(DECOMPILE_STACK_BYTES);
    if threads != 0 {
        builder = builder.num_threads(threads);
    }
    builder.build_global()
}

/// Run `work` on a thread with a [`DECOMPILE_STACK_BYTES`] stack and return
/// its result (a panic in `work` resumes in the caller).
pub fn with_decompile_stack<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
    let thread = std::thread::Builder::new()
        .name("decompile".into())
        .stack_size(DECOMPILE_STACK_BYTES)
        .spawn(work)
        .expect("spawn the decompile thread");
    thread.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic))
}

pub fn decompile_bytecode(bytecode: &[u8], encode_key: u8) -> String {
    decompile_bytecode_with_script_name(bytecode, encode_key, None)
}

/// Extract the immutable bytecode-level upvalue graph without running the
/// lifter, SSA, naming, or formatting passes.
pub fn analyze_upvalues_raw(
    bytecode: &[u8],
    encode_key: u8,
) -> Result<upvalue_analysis::RawUpvalueAnalysis, String> {
    match deserializer::deserialize(bytecode, encode_key)
        .map_err(|error| format!("deserialize: {error}"))?
    {
        Bytecode::Error(message) => Err(message),
        Bytecode::Chunk(chunk) => Ok(upvalue_analysis::RawUpvalueAnalysis::build(&chunk)),
    }
}

pub fn decompile_bytecode_with_script_name(
    bytecode: &[u8],
    encode_key: u8,
    script_name: Option<&str>,
) -> String {
    decompile_bytecode_with_options(
        bytecode,
        encode_key,
        script_name,
        DecompileOptions::default(),
    )
}

pub fn decompile_bytecode_with_options(
    bytecode: &[u8],
    encode_key: u8,
    script_name: Option<&str>,
    options: DecompileOptions,
) -> String {
    try_decompile_bytecode_with_options(bytecode, encode_key, script_name, options).unwrap()
}

/// Like [`decompile_bytecode_with_script_name`] but returns the chunk-level
/// deserialize failure as `Err` instead of panicking. Used by the batch
/// (`decompile-folder`) driver so a malformed or empty input is reported as a
/// failure rather than crashing the whole run.
pub fn try_decompile_bytecode_with_script_name(
    bytecode: &[u8],
    encode_key: u8,
    script_name: Option<&str>,
) -> Result<String, String> {
    try_decompile_bytecode_with_options(
        bytecode,
        encode_key,
        script_name,
        DecompileOptions::default(),
    )
}

pub fn try_decompile_bytecode_with_options(
    bytecode: &[u8],
    encode_key: u8,
    script_name: Option<&str>,
    options: DecompileOptions,
) -> Result<String, String> {
    try_decompile_bytecode_internal(bytecode, encode_key, script_name, options, false)
        .map(|artifact| artifact.source)
        .map_err(|error| error.message)
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct DecompileArtifact {
    pub source: String,
    pub upvalue_analysis: Option<upvalue_analysis::ScriptUpvalueAnalysis>,
}

/// Machine-readable evidence for a decompilation rejection. Keeping this
/// independent of CFG internals lets batch/web callers publish actionable
/// per-function diagnostics without changing successful source output.
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct DecompileDiagnostic {
    pub stage: String,
    pub code: String,
    pub function: String,
    pub message: String,
}

/// A decompilation failure with optional per-function evidence. Existing
/// string-returning APIs render this via `Display`; diagnostic callers can
/// consume the structured vector directly.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DecompileFailure {
    pub message: String,
    pub diagnostics: Vec<DecompileDiagnostic>,
}

impl DecompileFailure {
    fn message(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            diagnostics: Vec::new(),
        }
    }
}

impl std::fmt::Display for DecompileFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)?;
        if !self.diagnostics.is_empty() {
            // Preserve the legacy prefix while appending a parseable JSON
            // envelope for folder manifests and other machine consumers.
            let json = serde_json::to_string(&self.diagnostics).map_err(|_| std::fmt::Error)?;
            write!(f, " | diagnostics={json}")?;
        }
        Ok(())
    }
}

impl std::error::Error for DecompileFailure {}

pub fn try_decompile_bytecode_artifact(
    bytecode: &[u8],
    encode_key: u8,
    script_name: Option<&str>,
) -> Result<DecompileArtifact, String> {
    try_decompile_bytecode_artifact_with_options(
        bytecode,
        encode_key,
        script_name,
        DecompileOptions::default(),
    )
}

pub fn try_decompile_bytecode_artifact_with_options(
    bytecode: &[u8],
    encode_key: u8,
    script_name: Option<&str>,
    options: DecompileOptions,
) -> Result<DecompileArtifact, String> {
    try_decompile_bytecode_internal(bytecode, encode_key, script_name, options, true)
        .map_err(|error| error.message)
}

/// Diagnostic variant preserving typed per-function failure evidence.
pub fn try_decompile_bytecode_artifact_with_diagnostics(
    bytecode: &[u8],
    encode_key: u8,
    script_name: Option<&str>,
    options: DecompileOptions,
) -> Result<DecompileArtifact, DecompileFailure> {
    try_decompile_bytecode_internal(bytecode, encode_key, script_name, options, true)
}

fn try_decompile_bytecode_internal(
    bytecode: &[u8],
    encode_key: u8,
    script_name: Option<&str>,
    options: DecompileOptions,
    emit_upvalue_analysis: bool,
) -> Result<DecompileArtifact, DecompileFailure> {
    // All fallible APIs share the same recovery boundary, including parsing,
    // lifting and final formatting. Worker builds must use panic=unwind too.
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let mut sharing = Default::default();
        let mut options = options;
        loop {
            // Returning from an attempt drops its AST, analyses and thread-local
            // scopes before the next one starts. Recursive retries kept all of
            // that state alive until the final attempt finished.
            match decompile_bytecode_internal(bytecode, encode_key, script_name, options, emit_upvalue_analysis, sharing)? {
                DecompileAttempt::Complete(artifact) => return Ok(artifact),
                DecompileAttempt::Retry(next) => sharing = next,
                DecompileAttempt::RetryCompact => options.compact_style = true,
            }
        }
    }))
    .unwrap_or_else(|payload| Err(DecompileFailure::message(format!(
        "panicked: {}", panic_payload_message(payload.as_ref())
    ))))
}

enum DecompileAttempt {
    Complete(DecompileArtifact),
    Retry(ast::coalesce_locals::Sharing),
    /// Locals sharing all the storage they may still need more than Luau
    /// allows: write branches as `if` expressions, which declare none.
    RetryCompact,
}

/// `sharing`: which locals share storage before the passes that fold them
/// (see `coalesce_generated_locals_in_function`); freer only when an attempt
/// leaves a function over Luau's local limit.
fn decompile_bytecode_internal(
    bytecode: &[u8],
    encode_key: u8,
    script_name: Option<&str>,
    options: DecompileOptions,
    emit_upvalue_analysis: bool,
    sharing: ast::coalesce_locals::Sharing,
) -> Result<DecompileAttempt, DecompileFailure> {
    // Reset the per-thread local-id sequence so this decompilation's `RcLocal`
    // ids (and thus the FxHash-iteration order that depends on them, and the
    // generated local names) are independent of any earlier work this thread
    // did. Without this, parallel `decompile-folder` runs are nondeterministic
    // even though each file is processed on a single thread. See ast::RcLocal.
    if options.compact_annotations && !(emit_upvalue_analysis && options.emit_binding_provenance) {
        return Err(DecompileFailure::message("compact annotations require an artifact API with binding provenance"));
    }
    ast::reset_local_ids();
    let stats_scope = ast::reconstruction_stats::enter(stats::enabled());
    let _total_timer = prof::Timer::new(&prof::TOTAL);
    let call_origins = ast::call_origins::enter(emit_upvalue_analysis && options.emit_binding_provenance);
    let profile_context = profile::context(script_name, bytecode);
    let _profile_context = ast::telemetry::enter(profile_context.clone());
    let _profile_file = ast::telemetry::Span::new("DECOMPILE");
    ast::telemetry::count("input_bytes", bytecode.len() as u64);
    let profile_deser = ast::telemetry::Span::new("DESER_LIFT");
    let deser_timer = prof::Timer::new(&prof::DESER_LIFT);
    let chunk = deserializer::deserialize(bytecode, encode_key)
        .map_err(|e| DecompileFailure::message(format!("deserialize: {e}")))?;
    match chunk {
        Bytecode::Error(msg) => Ok(DecompileAttempt::Complete(DecompileArtifact {
            source: compile_error_source(&msg),
            upvalue_analysis: None,
        })),
        Bytecode::Chunk(chunk) => {
            validate_prototype_graph(&chunk.functions, chunk.main)
                .map_err(DecompileFailure::message)?;
            validate_source_spellings(&chunk).map_err(DecompileFailure::message)?;
            bytecode_validate::validate(&chunk).map_err(DecompileFailure::message)?;
            bytecode_validate::admit_open_call_order(&chunk).map_err(DecompileFailure::message)?;
            if std::env::var_os("MEDAL_DUMP_TYPES").is_some() {
                debug_dump_types(&chunk);
            }
            let raw_upvalue_analysis =
                emit_upvalue_analysis.then(|| upvalue_analysis::RawUpvalueAnalysis::build(&chunk));
            let setup_timer = prof::Timer::new(&prof::SETUP);
            // Which prototypes Luau inlined somewhere, read off line info.
            let mut inlined_prototypes = vec![false; chunk.functions.len()];
            // The inlined copies of each helper in each function, read off
            // line info (`ast::deinline::evidence`): none without it.
            let mut inlined_copies = None;
            let _reconstruction_search = if chunk.functions.len() <= 4096
                && chunk.functions.iter().map(|p| p.instructions.len()).sum::<usize>() <= ast::reconstruction_search::PC_LIMIT {
                if chunk.functions.len() == 1 {
                    ast::reconstruction_search::enter_single_prototype(chunk.functions[0].instructions.len())
                } else {
                    let lines: Vec<Vec<Option<u32>>> = chunk.functions.iter().map(upvalue_analysis::decode_source_lines).collect();
                    inlined_prototypes = reconstruction_candidates::inlined_prototypes(&chunk.functions, &lines);
                    inlined_copies = {
                        let _span = ast::telemetry::Span::new("DESER_INLINED_COPIES");
                        reconstruction_candidates::inlined_copies(&chunk.functions, &lines, chunk.main)
                    };
                    if ast::env_flag!("MEDAL_TRACE_COPIES") && let Some(copies) = &inlined_copies {
                        let mut rows: Vec<_> = copies.copies.iter().collect();
                        rows.sort();
                        for ((caller, helper), count) in rows {
                            eprintln!("COPIES caller=p{caller} helper=p{helper} copies={count}");
                        }
                    }
                    ast::reconstruction_search::enter(lines)
                }
            } else { ast::reconstruction_search::enter_truncated() };
            // In-place updates print as one variable (`offset += 1`) only in a
            // function that line info shows holds no inlined copy and that Luau
            // inlined nowhere: a copy and its helper must keep one shape to
            // unify. Without line info that is unknown, so nothing changes.
            let self_updates: Vec<bool> = match &inlined_copies {
                Some(copies) => {
                    let mut holds = vec![false; chunk.functions.len()];
                    for &(caller, _) in &copies.present {
                        if let Some(slot) = holds.get_mut(caller as usize) { *slot = true; }
                    }
                    (0..chunk.functions.len()).map(|proto| !holds[proto] && !inlined_prototypes[proto]).collect()
                }
                // A lone prototype has no helper to have inlined.
                None if chunk.functions.len() == 1 => vec![true],
                None => vec![false; chunk.functions.len()],
            };
            let _inlined_copies = ast::deinline::evidence::enter(inlined_copies);
            let capture_effects = capture_effects::CaptureEffects::build(&chunk);
            let globals = std::sync::Arc::new(chunk_globals(&chunk));
            let vector_spelling = vector_spelling(&globals, encode_key == 203);
            // A global no identifier spells is written `getfenv(1)["name"]`,
            // which needs the standard `getfenv` reading the environment the
            // global is read from: code naming getfenv or setfenv may
            // replace either.
            if globals.unspellable && code_names_environment_function(&chunk) {
                return Err(DecompileFailure::message(
                    "a global name no identifier spells, in a chunk that names getfenv or setfenv",
                ));
            }
            drop(setup_timer);
            ast::telemetry::count("capture_readonly_slots", capture_effects.readonly.iter()
                .flatten().filter(|&&readonly| readonly).count() as u64);
            ast::telemetry::count("capture_readonly_refused", u64::from(capture_effects.refusal.is_some()));
            let mut lifted = Vec::new();
            let root_function_id = emit_upvalue_analysis.then(|| format!("root:p{}", chunk.main));
            let root_function = Arc::<Mutex<ast::Function>>::default();
            if let Some(root_function_id) = root_function_id.as_ref() {
                let mut root = root_function.lock();
                root.bytecode_proto_id = Some(chunk.main);
                root.bytecode_function_id = Some(root_function_id.clone());
            }
            let mut stack = vec![(root_function, chunk.main, root_function_id)];
            let mut loaded_constants = ast::closure_identity::LoadedConstants::default();
            while let Some((ast_func, func_id, static_function_id)) = stack.pop() {
                ast::reconstruction_search::register_function(Arc::as_ptr(&ast_func) as usize, func_id);
                let typed_locals = {
                    let proto = &chunk.functions[func_id];
                    let (annotations, hints) = parameter_types_from_bytecode(
                        proto.type_info.as_ref(),
                        usize::from(proto.num_parameters),
                        &chunk.userdata_type_names,
                    );
                    let mut ast_func = ast_func.lock();
                    ast_func.parameter_annotations = annotations;
                    ast_func.parameter_name_hints = hints;
                    let lines = upvalue_analysis::decode_source_lines(proto);
                    if lines.iter().any(Option::is_some) {
                        ast_func.source_lines = ast::source_lines::SourceLines::of(
                            std::iter::once(proto.line_defined as u32).chain(lines.into_iter().flatten())
                        );
                    }
                    typed_local_hints_from_bytecode(
                        proto.type_info.as_ref(),
                        &chunk.userdata_type_names,
                    )
                };
                let lifted_start = ast::current_local_id();
                let (mut function, upvalues, child_functions) = Lifter::lift(
                    &chunk.functions,
                    &chunk.string_table,
                    chunk.version,
                    func_id,
                    static_function_id,
                    &typed_locals,
                    emit_upvalue_analysis && options.emit_binding_provenance,
                );
                function.lifted_ids = lifted_start..ast::current_local_id();
                function.globals = globals.clone();
                function.may_hold_closures = !child_functions.is_empty();
                lifted.push((ast_func, function, upvalues));
                // The whole-program decompile order determines the monotonic
                // local-id assignment and thus the generated local names, so it
                // must be deterministic. `child_functions` is already in bytecode
                // (PC) order; sort it by the bytecode `func_index` (a STABLE sort,
                // so PC order breaks any `func_index` ties — the same proto can be
                // instantiated by several closure sites) for a fully reproducible
                // order independent of heap addresses.
                loaded_constants.record_prototype(child_functions.iter().map(|(function, _, _)| &function.0));
                for (child, func_index, _) in &child_functions {
                    child.0.lock().inlined_by_compiler = inlined_prototypes[*func_index];
                }
                let mut children = child_functions
                    .into_iter()
                    .map(|(a, f, function_id)| (a.0, f, function_id))
                    .collect::<Vec<_>>();
                children.sort_by_key(|&(_, func_index, _)| func_index);
                stack.extend(children);
            }

            let main = Arc::clone(&lifted.first().unwrap().0);
            // Lifting (above) minted ids in `[0, id_base)`. Give each function a
            // disjoint, stride-spaced id range keyed by its position in the
            // deterministic lift order, so the ids it mints are independent of
            // scheduling once the loop is parallelized. STRIDE ≫ any plausible
            // per-function local count, and the first base equals the lifting
            // high-water mark, so the ranges never overlap each other or lifting.
            // The output does NOT depend on the absolute id values (only on the
            // per-function creation ORDER, which is thread-independent) — verified
            // byte-identical to the serial path — so no post-merge renumber is
            // needed; the strided bases alone make the whole pipeline deterministic.
            drop(deser_timer);
            drop(profile_deser);
            let id_base = ast::current_local_id();
            let func_count = lifted.len() as u64;
            const ID_STRIDE: u64 = 1 << 40;
            let par_timer = prof::Timer::new(&prof::PAR_LOOP_WALL);
            let profile_parallel = ast::telemetry::Span::new("PAR_LOOP_WALL");
            // Decompile every function in parallel. Each function is independent
            // (its only cross-function coupling was the shared monotonic id
            // counter, now made per-function and scheduling-independent via the
            // stride-spaced base above). `catch_unwind` + the process-global quiet
            // panic hook isolate a panicking function without racing; the catch
            // appends an unlowered marker so the final chunk invariant reports a
            // failure instead of accepting a comment-only body.
            // Collect into an index-ordered Vec first so the result is
            // deterministic regardless of completion order, then build the map.
            use rayon::prelude::*;
            let decompiled = lifted
                .into_par_iter()
                .enumerate()
                .map(|(func_idx, (ast_function, function, upvalues_in))| {
                    use std::{fmt::Write, panic};

                    // LOAD-BEARING for both single and batch determinism: every
                    // closure that mints an `RcLocal` MUST re-base the thread-local
                    // id counter here, as its first act, before any `RcLocal::new`.
                    // The base depends only on `func_idx` (deterministic lift order),
                    // so a function's ids are independent of the rayon worker that
                    // runs it and of any sibling work stolen onto that worker —
                    // including, under `decompile_batch`, functions from a *different*
                    // script. Do not introduce id minting above this line or move the
                    // serial tail into a rayon region without an equivalent re-base.
                    ast::set_local_id_base(id_base + func_idx as u64 * ID_STRIDE);
                    let function_id = function.id;
                    let live_self_updates = self_updates.get(function_id).copied().unwrap_or(false);
                    let readonly_upvalues = capture_effects.readonly.get(function_id)
                        .map(Vec::as_slice).unwrap_or(&[]);
                    let written_slots = capture_effects.refusal.is_none().then_some(capture_effects.written.as_slice());
                    let _profile_context = ast::telemetry::enter(profile_context.as_ref().map(|c| c.prototype(function_id)));
                    let _profile_function = ast::telemetry::Span::new("FUNCTION");
                    let mut args = std::panic::AssertUnwindSafe(Some((
                        ast_function.clone(),
                        function,
                        upvalues_in,
                    )));

                    // Panic suppression is handled process-globally by
                    // install_quiet_panic_hook(). We must NOT swap the global
                    // panic hook here: under the parallel `decompile-folder`
                    // driver many threads run this concurrently, and racing
                    // set_hook/take_hook corrupts the hook. catch_unwind alone
                    // isolates the per-function panic.
                    let result = panic::catch_unwind(move || {
                        let _function_timer = prof::Timer::new(&prof::F_TOTAL);
                        let (ast_function, function, upvalues_in) = args.take().unwrap();
                        decompile_function(
                            ast_function,
                            function,
                            upvalues_in,
                            options.control_flow_policy,
                            readonly_upvalues,
                            written_slots,
                            sharing,
                            live_self_updates,
                        )
                    });

                    match result {
                        Ok(r) => r,
                        Err(e) => {
                            ast::telemetry::count("panicked_functions", 1);
                            let panic_information = match e.downcast::<String>() {
                                Ok(v) => *v,
                                Err(e) => match e.downcast::<&str>() {
                                    Ok(v) => v.to_string(),
                                    _ => "Unknown Source of Error".to_owned(),
                                },
                            };

                            let mut message = String::new();
                            writeln!(message, "failed to decompile").unwrap();
                            // writeln!(message, "function {} panicked at '{}'", function_id, panic_information).unwrap();
                            // if let Some(backtrace) = BACKTRACE.with(|b| b.borrow_mut().take()) {
                            //     write!(message, "stack backtrace:\n{}", backtrace).unwrap();
                            // }

                            let mut body = ast_function.lock();
                            body.body.extend(
                                message
                                    .trim_end()
                                    .split('\n')
                                    .map(|s| ast::Comment::new(s.to_string()).into()),
                            );
                            // Keep the per-function isolation guarantee, but do
                            // not turn a panic into a successful comment-only
                            // function.  The explicit unlowered marker is
                            // rejected by the chunk-level invariant after all
                            // functions are joined, so this item is reported as
                            // a real decompile failure instead of silently
                            // dropping its code.
                            body.body.extend(unsupported_structuring_sentinel().0);
                            drop(body);
                            (
                                ByAddress(ast_function),
                                Vec::new(),
                                Some(DecompileDiagnostic {
                                    stage: "function".to_string(),
                                    code: "panic".to_string(),
                                    function: format!("p{function_id}"),
                                    message: panic_information,
                                }),
                                None,
                            )
                        }
                    }
                })
                .collect::<Vec<_>>();
            drop(par_timer);
            drop(profile_parallel);
            let mut function_diagnostics = Vec::new();
            let mut function_traces = Vec::new();
            let mut upvalues = FxHashMap::default();
            for (function, values, diagnostic, trace) in decompiled {
                if let Some(trace) = trace { function_traces.push(trace); }
                if let Some(diagnostic) = diagnostic {
                    function_diagnostics.push(diagnostic);
                }
                upvalues.insert(function, values);
            }

            // The rayon driver thread participated in the pool, so its thread-local
            // id counter is now left at some function's (scheduling-dependent)
            // strided range. The single-threaded serial tail below runs on this
            // thread; pin the counter to a fixed value above every function range
            // so any local it mints (e.g. `split_reused_loop_local` in name_locals)
            // gets a deterministic id. Today those are all NAMED locals whose
            // rendering is id-independent, but this keeps determinism structural
            // rather than incidental.
            ast::set_local_id_base(id_base + func_count * ID_STRIDE);

            let main = ByAddress(main);
            upvalues.remove(&main);
            let main_function = Arc::try_unwrap(main.0).unwrap().into_inner();
            let mut body = main_function.body;
            let mut chunk_orphans = main_function.orphans;
            // Whether a nested function kept an orphan aside for the
            // de-inliner, or left a function-name fold to it.
            let (nested_orphans, named_store_folds) = upvalues.keys().fold((false, false), |(orphans, folds), function| {
                let function = function.0.lock();
                (orphans || !function.orphans.is_empty(), folds || function.named_store_fold)
            });
            let folded_slots = folded_capture_slots(&chunk);
            let fresh_copies;
            let mut linked_upvalue_bindings = BTreeMap::new();
            {
                ptime!(S_LINK_UPVALUES);
                link_upvalues(&mut body, &mut upvalues);
                ast::link_upvalues::link_orphans(&mut chunk_orphans, &mut upvalues);
                // Copies of one shared closure constant its cache makes anew
                // on every run, then literals whose captured constant Luau
                // folded, read it again.
                fresh_copies = loaded_constants.mark_uncached_copies(&body);
                ast::folded_captures::read_folded_captures(&mut body, &folded_slots, &upvalues);
                if emit_upvalue_analysis {
                    collect_linked_upvalue_bindings(&mut body, &mut linked_upvalue_bindings);
                }
            }
            // Keyed by every function body: kept, it would make each body look
            // shared to the passes that copy a shared one before changing it.
            drop(upvalues);
            // Opt-in, read-only stage snapshots for output-quality investigation.
            // Formatting has no emission observer here and never assigns names.
            let dump_stages = std::env::var("MEDAL_DUMP_AST_STAGES").ok();
            let dump_stage = |stage: &str, body: &ast::Block| {
                if dump_stages.as_deref().is_some_and(|selection|
                    selection == "all" || selection.split(',').any(|selected| selected.trim() == stage))
                {
                    eprintln!("---- AST-STAGE {stage} {} ----\n{body}\n---- END AST-STAGE {stage} ----",
                        script_name.unwrap_or("?"));
                }
            };
            dump_stage("linked", &body);
            // `r = c and x or d and y or r` from the jumps Luau compiles it
            // to, before the de-inliners compare helpers with their copies.
            ast::conditional_expressions::fold_value_chains(&mut body);
            // Reverse continuation cloning introduced while structuring inlined
            // early returns.  This is the structured cross-jumping half of P1:
            // exact common tails are shared before the statement de-inliner tries
            // to recover helper calls from the now-compact regions.
            if std::env::var_os("MEDAL_DUMP_PRE_DEINLINE").is_some() {
                eprintln!(
                    "---- PRE-DEINLINE {} ----
{body}
---- END PRE-DEINLINE ----",
                    script_name.unwrap_or("?")
                );
            }
            {
                let _t = crate::prof::Timer::new(&crate::prof::S_FACTOR_INITIAL);
                let span = ast::telemetry::Span::ast("S_FACTOR_INITIAL", &body, true);
                let changed = ast::factor_common_tails::factor_common_tails(&mut body);
                ast::telemetry::count("changed_calls", u64::from(changed));
                span.finish_ast(&body, true);
            }
            loop {
                ast::telemetry::count("deinline_factor_iterations", 1);
                {
                    let _t = crate::prof::Timer::new(&crate::prof::S_DEINLINE);
                    let span = ast::telemetry::Span::ast("S_DEINLINE", &body, true);
                    // A literal kept aside back in the tree is scanned again.
                    while ast::deinline::deinline_orphans_in_with_literal_numbers(&mut body, &mut chunk_orphans,
                        nested_orphans, !options.assume_standard_libraries) {}
                    span.finish_ast(&body, true);
                }
                // Replacing an inlined region by a call can make formerly
                // different branch tails identical. Cross-jump those fresh
                // tails, then let de-inline consume any newly exposed site.
                let changed = {
                    let _t = crate::prof::Timer::new(&crate::prof::S_FACTOR_FIXEDPOINT);
                    let span = ast::telemetry::Span::ast("S_FACTOR_FIXEDPOINT", &body, true);
                    let changed = ast::factor_common_tails::factor_common_tails(&mut body);
                    ast::telemetry::count("changed_calls", u64::from(changed));
                    span.finish_ast(&body, true);
                    changed
                };
                if !changed {
                    break;
                }
            }
            {
                // The function-name folds the SSA inliner left for the
                // de-inliner: `M.F = F` -> `function M.F` where no call of
                // `F` was rebuilt.
                let _span = ast::telemetry::Span::new("S_FOLD_FUNCTION_NAMES");
                if named_store_folds {
                    ast::fold_function_names::fold_function_names(&mut body);
                }
            }
            dump_stage("statement_deinline", &body);
            // Tier-B fallback for terminal continuations that cannot be hoisted
            // through every structured branch. It has its own bounded fixed point;
            // running de-inline again was measured byte-identical on the corpus.
            if !options.no_synth_helpers {
                ptime!(S_SYNTH_HELPERS);
                ast::synthesize_terminal_helpers::synthesize_terminal_helpers(&mut body);
            }
            {
                ptime!(S_CLEANUP_RETURNS);
                ast::cleanup_returns::cleanup_redundant_returns(&mut body);
                ast::flatten_guards::flatten_terminal_tail_guards(&mut body);
            }
            // Restore the per-iteration snapshot of a by-value (`Upvalue::Copy`)
            // capture that out-of-SSA coalescing merged onto a mutated (loop)
            // variable (C6). Runs before `name_locals` so the `local snap = L` it
            // mints gets named, and before `inline_temps`/`copy_cleanup` (which then
            // protect it as a captured local).
            //
            // First, inlined copies of one shared closure constant that
            // de-inline left behind become one binding wherever their identity
            // can be compared (`closure_identity`). The closures recorded while
            // lifting tell when no copies exist, which skips the walk.
            {
                ptime!(S_MATERIALIZE);
                loaded_constants.share(&mut body);
                ast::materialize_value_captures::materialize_value_captures(&mut body);
            }
            {
                ptime!(S_ARITH_DEINLINE);
                let span = ast::telemetry::Span::ast("S_ARITHMETIC_DEINLINE_EARLY", &body, true);
                ast::expr_deinline::arithmetic_deinline_early(&mut body);
                span.finish_ast(&body, true);
            }
            dump_stage("arithmetic_deinline", &body);
            {
                ptime!(S_REHOIST_CONSTANTS);
                ast::rehoist_constants::rehoist_constants(&mut body);
            }
            if options.synthesize_arithmetic_loops {
                ptime!(S_REROLL_ARITHMETIC);
                ast::reroll_arithmetic::reroll_arithmetic(&mut body);
            }
            // `x, y = f()` before naming sees the call's results land in `x, y`.
            ast::fold_tuple_copies::fold_tuple_copies(&mut body);
            let legacy_naming = {
                ptime!(S_NAME_LOCALS);
                name_locals_with_evidence(
                    &mut body,
                    true,
                    script_name,
                    NameLocalOptions {
                        dont_reuse_var: options.dont_reuse_var,
                        vector_spelling,
                    },
                    emit_upvalue_analysis && options.emit_binding_provenance,
                )
            };
            dump_stage("named", &body);
            // §2.8: recover OOP colon-method definitions. Runs after name_locals
            // (so first params are named `p`/`pN`) and before inline_temps (whose
            // receiver-deref shapes — `p:sibling()`, `p._field`, `p.field = ..` —
            // this pass keys on must still be present). Renames a genuine
            // receiver param[0] to `self`; the formatter then emits colon-form.
            {
                ptime!(S_RECOVER_METHODS);
                ast::recover_methods::recover_methods(&mut body);
            }
            // `local v = a; if v then v = f(x) end`, left by a call rebuilt in
            // the branch, as `local v = a and f(x)` before temps fold.
            ast::conditional_expressions::fold_self_guards(&mut body);
            {
                ptime!(S_INLINE_TEMPS_1);
                ast::inline_temps::inline_single_use_temps(&mut body);
            }
            dump_stage("inline_temps", &body);
            // V2 keeps branch assignments/returns as statements. Select/phi
            // binding analysis happens before SSA destruction; emission does
            // not need to fold those regions into IfExpression initializers.
            {
                ptime!(S_COND_EXPRS);
                if options.compact_style {
                    ast::conditional_expressions::reconstruct_conditional_expressions(&mut body);
                } else {
                    ast::conditional_expressions::reconstruct_short_circuit_expressions(&mut body);
                }
            }
            // Expression helpers whose sites are already whole: rebuilt here,
            // the copies Luau made of their arguments fold into the call below
            // like any other argument temp. The later run takes the rest.
            {
                ptime!(S_EXPR_DEINLINE);
                ast::expr_deinline::expr_deinline(&mut body);
            }
            // Rebuild declarative table trees from the leaves upward. Inlining a
            // child table can make a parent's formerly-separated field writes
            // contiguous, so the two monotone passes share capture facts and a
            // fixed point.
            {
                ptime!(S_REBUILD_TABLES);
                ast::inline_temps::rebuild_ui_expression_trees(&mut body);
            }
            dump_stage("ui_rebuild", &body);
            // Calls make property-assignment receivers hard to scan and can
            // already exist before the UI inliner. Restore the single-value
            // receiver temp after all UI-tree collapsing is complete.
            {
                ptime!(S_MATERIALIZE_CALL_RECEIVERS);
                ast::materialize_call_receivers::materialize_call_assignment_receivers(&mut body);
            }
            // Redundant local-copy cleanup (proposal §2.9 A): delete junk
            // `local dst = src` aliases and substitute `src` for `dst`. Runs
            // AFTER the second inline_temps (the copies are only stabilized once
            // all single-use temps + table rebuild are done) and BEFORE
            // expr_deinline (which neither creates nor consumes this idiom). With
            // pass (B) below it reproduces the source `lastStats.floors += 1`.
            {
                ptime!(S_COPY_CLEANUP);
                ast::copy_cleanup::copy_cleanup(&mut body);
            }
            dump_stage("copy_cleanup", &body);
            // Eliminate redundant `x = nil` stores left by SSA phi-node
            // materialization (a predeclared `local x` then explicit `x = nil` on
            // every path it stays nil). A forward "definitely-nil" dataflow deletes
            // a `x = nil` only when x is provably already nil there. Runs after
            // the write-count-gated `inline_single_use_temps`/`copy_cleanup`
            // (whose decisions a write-count change here must not perturb). BEFORE
            // `recover_guard_continue` (which must stay last).
            {
                ptime!(S_ELIMINATE_NIL);
                ast::eliminate_nil::eliminate_redundant_nil(&mut body);
            }
            // Expression-level de-inline (proposal §7): recover small pure scalar
            // helpers that `-O2` inlined as a sub-expression of a caller's
            // condition/RValue. Runs before normalize_conditions: the
            // latter De-Morgans a `not (helper-body)` call-site copy into a
            // disjunction that no longer matches the conjunctive helper body. Run
            // here while both sides retain their reconstructed expression trees; the
            // emitted `not helperName(args)` is then preserved by normalize.
            {
                ptime!(S_EXPR_DEINLINE);
                ast::expr_deinline::expr_deinline(&mut body);
            }
            dump_stage("expression_deinline", &body);
            // Balance only after expression de-inline has had the original
            // scalar tree available for helper matching. Expanding a long
            // conditional before this point would hide recoverable helpers such
            // as `getEffectKind` behind fresh statement-level control flow.
            {
                ptime!(S_REBALANCE_EXPRS);
                ast::rebalance_expressions::rebalance_expressions(&mut body);
            }
            // P5: low-risk final cleanup. This may fold literal boolean branches,
            // so it runs before the final condition normalization/guard passes.
            {
                ptime!(S_CLEANUP_FINAL);
                ast::cleanup_final::cleanup_final(&mut body, script_name);
            }
            dump_stage("cleanup_final", &body);
            // Normalize boolean/condition shapes (proposal §10): collapse
            // reconstructed `if c then a else b` ternaries into and/or/not and
            // De-Morgan `not (...)` conditions. NaN-safe by default (relational
            // complements require proof for both operands) and never calls the
            // generic reducer, so it is safe before recover_guard_continue.
            {
                ptime!(S_NORMALIZE_CONDS);
                ast::terminal_returns::reconstruct_terminal_returns(&mut body);
                dump_stage("terminal_returns", &body);
                ast::canonicalize_branches::canonicalize_branches(&mut body);
                ast::normalize_conditions::normalize_for_statement_output(
                    &mut body,
                    options.assume_no_nan,
                );
            }
            // MUST remain the last pass that reduces/complements conditions.
            // Later select lowering only wraps values in literal `not`; the
            // manufactured `not (a < b)` would be turned into the NaN-unsafe
            // `a >= b` if any later pass reduced it.
            {
                ptime!(S_GUARD_CONTINUE);
                ast::recover_guard_continue::recover_guard_continue(&mut body);
            }
            // Late conditional/guard reconstruction can expose an already-dead
            // suffix after `return` (and Luau requires return to be last in its
            // block). This cleanup only truncates unreachable statements and
            // removes redundant function-tail void returns; it never rewrites a
            // condition, so the NaN-safety invariant above remains intact.
            {
                ptime!(S_CLEANUP_RETURNS);
                ast::cleanup_returns::cleanup_redundant_returns(&mut body);
                ast::flatten_guards::flatten_terminal_tail_guards(&mut body);
            }
            dump_stage("final_guards", &body);
            // Presentation-only control flow runs after every helper matcher.
            // It keeps lexical declarations scoped and never complements a
            // comparison or moves a continue across a loop condition.
            ast::cleanup_control_flow::cleanup_control_flow(&mut body);
            dump_stage("final_control_flow", &body);
            // Luau has no `goto` or labels.  The structurer uses them only as an
            // internal edge representation, so allowing either AST node to reach
            // formatting would produce source that Luau cannot parse.  Keep this
            // as a hard chunk-level invariant (including every nested closure): a
            // future unsupported CFG shape must be reported as a decompile error,
            // never silently returned as invalid Luau.
            if ast::simplify_gotos::function_tree_has_residual_control(&body) {
                if function_diagnostics.is_empty() {
                    function_diagnostics.push(DecompileDiagnostic {
                        stage: "final_invariant".to_string(),
                        code: "residual_control_flow".to_string(),
                        function: format!("root:p{}", chunk.main),
                        message: "final AST still contains an internal goto/label or loop marker"
                            .to_string(),
                    });
                }
                return Err(DecompileFailure {
                    message:
                        "control-flow structuring failed: residual goto/label would be invalid Luau"
                            .to_string(),
                    diagnostics: function_diagnostics,
                });
            }
            // The final naming graph must not keep RcLocal references alive
            // during earlier cleanup (some passes inspect reference counts).
            // Import cleanup must precede the committed local introductions below.
            ast::fold_import_callees::fold_import_callees(&mut body);
            let mut local_producers = Vec::new();
            // Lower remaining scalar selects at their evaluation point. Only
            // literal `not` break guards are introduced; comparisons are never
            // complemented. No expression cleanup may erase these snapshots.
            let conditional_lowering = if chunk.version == 9 && !options.compact_style {
                ptime!(S_LOWER_SELECTS);
                let report = ast::lower_conditionals::lower_existing_conditionals(&mut body);
                if options.emit_binding_provenance {
                    local_producers.push(ast::local_producers::Pass {
                        pass: "conditional_lowering", rewrite_model: report.model,
                        introduced_locals: report.introduced_locals, ledger: report.introduced_bindings.clone(),
                    });
                }
                ast::telemetry::count("select_input", report.input_selects as u64);
                ast::telemetry::count("select_lowered", report.lowered_selects as u64);
                ast::telemetry::count("select_locals", report.introduced_locals as u64);
                ast::telemetry::count("select_refused_statements", report.refused_statements.values().sum::<usize>() as u64);
                ast::telemetry::count("select_budget_exhausted", u64::from(report.budget_exhausted));
                emit_upvalue_analysis.then(|| serde_json::to_value(report).expect("finite select report"))
            } else { None };
            let late_timer = prof::Timer::new(&prof::S_LATE);
            // Actual calls must survive folding; the constructor spellings of
            // bytecode constants below deliberately remain foldable.
            let input_fastcalls = chunk.functions.iter().any(|function| function.instructions.iter().any(|instruction|
                matches!(instruction, instruction::Instruction::BC { op_code: op_code::OpCode::LOP_FASTCALL
                    | op_code::OpCode::LOP_FASTCALL1 | op_code::OpCode::LOP_FASTCALL2
                    | op_code::OpCode::LOP_FASTCALL2K | op_code::OpCode::LOP_FASTCALL3, .. })));
            {
                let _t = prof::Timer::new(&prof::S_LATE_PRESERVE_BUILTINS);
                ast::preserve_builtin_calls::preserve_builtin_calls(&mut body, options.assume_standard_libraries, input_fastcalls);
            }
            // Repeating decimals as the fractions the compiler folded. Every
            // pass before this one sees the raw literals, as the de-inliner's
            // constant-folded argument recovery (E2) will need.
            {
                let _t = prof::Timer::new(&prof::S_LATE_SPELL_CONSTANTS);
                let _span = ast::telemetry::Span::new("S_SPELL_CONSTANTS");
                let numbers = chunk.functions.iter().flat_map(|function| &function.constants).filter_map(|constant| match constant {
                    deserializer::constant::Constant::Number(number) => Some(*number),
                    _ => None,
                });
                ast::spell_constants::Fractions::of_constants(numbers).spell(&mut body);
            }
            if options.assume_standard_libraries {
                let _t = prof::Timer::new(&prof::S_LATE_LIBRARY_CONSTANTS);
                ast::library_constants::spell_library_constants(&mut body, pristine_libraries(&globals));
            }
            let mut materialize_vectors = None;
            if chunk.functions.iter().any(|function| function.constants.iter().any(|constant| {
                matches!(constant, deserializer::constant::Constant::Vector(..)
                    | deserializer::constant::Constant::VectorD(..))
            })) {
                let _t = prof::Timer::new(&prof::S_LATE_MATERIALIZE_VECTORS);
                if let Some(pass) = ast::materialize_vectors::spell_vectors(&mut body, vector_spelling)
                    .map_err(DecompileFailure::message)?
                {
                    if emit_upvalue_analysis {
                        materialize_vectors = Some(serde_json::json!({
                            "model": pass.rewrite_model, "introduced_locals": pass.introduced_locals,
                            "introduced_bindings": pass.ledger,
                        }));
                    }
                    if options.emit_binding_provenance { local_producers.push(pass); }
                }
            }
            if options.compact_style {
                let _span = ast::telemetry::Span::new("S_COMPACT_CONDITIONALS");
                ast::compact_conditionals::compact_conditionals(&mut body);
            }
            // A closure the bytecode makes anew stays new where the output
            // would share it (`fresh_closures`).
            if fresh_copies > 0 || may_print_shared_fresh_closures(&chunk, !folded_slots.is_empty()) {
                let _t = prof::Timer::new(&prof::S_LATE_FRESH_CLOSURES);
                let _span = ast::telemetry::Span::new("S_FRESH_CLOSURES");
                ast::fresh_closures::keep_fresh_closures(&mut body);
            }
            {
                let _t = prof::Timer::new(&prof::S_LATE_FORWARD_DECLS);
                ast::forward_declarations::bare_forward_declarations(&mut body);
            }
            {
                let _t = prof::Timer::new(&prof::S_LATE_COMPOUND_BASES);
                ast::compound_bases::fold_compound_bases(&mut body);
            }
            {
                let _t = prof::Timer::new(&prof::S_LATE_UNTRUNCATE_ARGS);
                ast::untruncate_arguments::untruncate_arguments(&mut body, options.assume_standard_libraries);
            }
            // Preserve unfinished array stores and the original hash allocation.
            // An AUX word reading as an allocation only costs the walk.
            let mut table_open_list_snapshots = None;
            if chunk.functions.iter().any(|function| function.instructions.iter().any(|instruction| {
                matches!(instruction, instruction::Instruction::BC { op_code: op_code::OpCode::LOP_SETLIST | op_code::OpCode::LOP_NEWTABLE, .. })
            })) {
                let _t = prof::Timer::new(&prof::S_LATE_RESERVE_TABLE);
                let _span = ast::telemetry::Span::new("S_RESERVE_TABLE_SLOTS");
                let reservation = ast::rebuild_table_literals::reserve_unfolded_table_slots(&mut body);
                if reservation == Err(ast::rebuild_table_literals::OPEN_LIST_TAIL) {
                    if let Some(pass) = ast::rebuild_table_literals::snapshot_open_list_constructors(&mut body) {
                        if emit_upvalue_analysis {
                            table_open_list_snapshots = Some(serde_json::json!({
                                "model": pass.rewrite_model, "introduced_locals": pass.introduced_locals,
                                "introduced_bindings": pass.ledger,
                            }));
                        }
                        if options.emit_binding_provenance { local_producers.push(pass); }
                    }
                    ast::rebuild_table_literals::reserve_unfolded_table_slots(&mut body)
                        .map_err(DecompileFailure::message)?;
                } else if reservation == Err(ast::rebuild_table_literals::LARGE_ALLOCATION)
                    && !globals.dynamic_environment
                    && !globals.unspellable
                    && !globals.written.contains(b"table".as_slice())
                {
                    ast::rebuild_table_literals::create_large_allocations(&mut body);
                    ast::rebuild_table_literals::reserve_unfolded_table_slots(&mut body)
                        .map_err(DecompileFailure::message)?;
                } else {
                    reservation.map_err(DecompileFailure::message)?;
                }
            }
            drop(late_timer);
            // Source `do` blocks the output flattened go back where a function
            // has more locals at once than Luau allows, before the final names
            // see their scopes.
            if ast::coalesce_locals::declared_locals_exceed_limit(&body) {
                ast::coalesce_locals::scope_declarations_over_limit(&mut body);
            }
            let name_inference = {
                ptime!(S_REFINE_NAMES);
                ast::refine_names::refine_final_names(&body, ast::refine_names::Options {
                    dont_reuse_var: options.dont_reuse_var,
                    emit_report: emit_upvalue_analysis && options.emit_binding_provenance,
                    ..Default::default()
                })
            };
            // Width uses final names; this pass preserves captured writes and
            // introduces no bindings after the naming graph has been dropped.
            if !options.compact_style {
                let _span = ast::telemetry::Span::new("S_READABLE_CONDITIONALS");
                ast::compact_conditionals::readable_conditionals(&mut body);
            }
            // Temporaries left apart for the folding passes may, where some
            // did not fold, push a huge function past the local or register
            // limit, as may source locals of `do` blocks the output flattens:
            // decompile again sharing more storage up front, and last with
            // branches written as `if` expressions. A source Luau refuses is
            // no output.
            let over_limit = if ast::coalesce_locals::declared_locals_exceed_limit(&body) {
                Some("more locals at once than Luau allows (200)")
            } else if ast::register_pressure::registers_exceed_limit(&body) {
                Some("more registers than Luau allows (255)")
            } else {
                None
            };
            if let Some(limit) = over_limit {
                if let Some(next) = sharing.next() {
                    ast::telemetry::count("eager_coalescing_retries", 1);
                    return Ok(DecompileAttempt::Retry(next));
                }
                if !options.compact_style {
                    ast::telemetry::count("compact_style_retries", 1);
                    return Ok(DecompileAttempt::RetryCompact);
                }
                return Err(DecompileFailure::message(format!(
                    "the output needs {limit}, even with locals sharing storage"
                )));
            }
            // `--!native` compiled the module natively; the hot comment leads
            // the source. A function's `@native` travels on its own node.
            if chunk.functions[chunk.main].flags & deserializer::function::LPF_NATIVE_MODULE != 0 {
                body.0.insert(0, ast::Comment::hot("native").into());
            }
            // No expression/condition mutation is permitted after this point.
            {
                let _span = ast::telemetry::Span::new("S_RETURN_TYPES");
                ast::return_types::annotate(&mut body);
            }
            let (out, source_occurrences, emission_map) = {
                ptime!(S_FORMAT);
                if emit_upvalue_analysis {
                    ast::formatter::format_with_emission_map_options(&body, Default::default(), options.emit_binding_provenance, options.compact_annotations)
                        .map_err(|_| DecompileFailure::message("formatting failed"))?
                } else {
                    (body.to_string(), Vec::new(), Default::default())
                }
            };
            if stats::enabled() {
                stats::record(script_name, stats_scope.finish(&body));
            }
            let upvalue_analysis = raw_upvalue_analysis.map(|raw| {
                let mut analysis = upvalue_analysis::reconcile_bindings(
                    raw,
                    &linked_upvalue_bindings,
                    &out,
                    &source_occurrences,
                );
                // The name audits are detailed reports, as binding provenance
                // is: a sidecar holds the upvalue facts a tool asks for.
                if options.emit_binding_provenance {
                    analysis.source_recovery = Some(source_recovery::audit(&chunk, &mut body, &analysis.functions));
                    analysis.name_inference = Some(source_recovery::naming_report(name_inference, legacy_naming));
                }
                analysis.capture_effects = Some(capture_effects.report());
                analysis.conditional_lowering = conditional_lowering;
                analysis.materialize_vectors = materialize_vectors;
                analysis.table_open_list_snapshots = table_open_list_snapshots;
                if options.emit_binding_provenance {
                    analysis.binding_provenance = Some(source_recovery::provenance_report(function_traces, &mut body, emission_map, local_producers, call_origins.take_report()));
                }
                analysis
            });
            Ok(DecompileAttempt::Complete(DecompileArtifact {
                source: out,
                upvalue_analysis,
            }))
        }
    }
}

/// A script Roblox could not compile is stored as a zero version byte and the
/// compiler's message, which is not Luau. Written as comments, one per line:
/// a lone `\r` ends a Luau comment as `\n` does, so both split lines.
fn compile_error_source(message: &str) -> String {
    let message = message.replace("\r\n", "\n");
    let message = message.trim_end_matches(['\n', '\r']);
    if message.is_empty() {
        return "-- Roblox could not compile this script".to_string();
    }
    let mut source = String::from("-- Roblox could not compile this script:");
    for line in message.split(['\n', '\r']) {
        source.push_str(if line.is_empty() { "\n--" } else { "\n-- " });
        source.push_str(line);
    }
    source
}

/// Rejects, before lifting, what no source spells, instead of printing
/// another program: CMPPROTO, a NAMECALL method no identifier names, a NaN
/// constant with a payload neither `0 / 0` nor `-(0 / 0)` makes, a FASTCALL
/// whose fallback call names another function than its builtin, a loop
/// prepared for `next` or `ipairs` over another generator. Only the first
/// comes from a compiler; the others from patched bytecode.
fn validate_source_spellings(chunk: &deserializer::chunk::Chunk) -> Result<(), String> {
    use crate::{instruction::Instruction, op_code::OpCode};
    use deserializer::constant::Constant;
    let spelled_nan = |value: f64| !value.is_nan() || value.to_bits() << 1 == 0x7ff8_0000_0000_0000 << 1;
    let spelled_component = |value: f32| !value.is_nan() || value.to_bits() << 1 == 0x7fc0_0000 << 1;
    for (prototype, function) in chunk.functions.iter().enumerate() {
        let string = |constant: u32| match function.constants.get(constant as usize) {
            Some(Constant::String(index)) => index.checked_sub(1).and_then(|index| chunk.string_table.get(index)).copied(),
            _ => None,
        };
        // The function each register was last loaded with in straight-line
        // code: the generator a generic loop is prepared over.
        let mut generators = [Generator::Unknown; 256];
        let targets = jump_targets(&function.instructions);
        let mut pc = 0;
        while let Some(instruction) = function.instructions.get(pc) {
            let (Instruction::BC { op_code, .. } | Instruction::AD { op_code, .. } | Instruction::E { op_code, .. }) =
                *instruction;
            let at = pc;
            pc += if op_code.has_aux() { 2 } else { 1 };
            let pc = at;
            if targets[pc] {
                generators = [Generator::Unknown; 256];
            }
            match *instruction {
                // With the standard environment a loop prepared for `next` or
                // `ipairs` iterates the table itself, whatever the generator;
                // otherwise it calls the generator. Source names one function
                // for both.
                Instruction::AD { op_code: op_code @ (OpCode::LOP_FORGPREP_NEXT | OpCode::LOP_FORGPREP_INEXT), a, .. } => {
                    let paths: &[&str] =
                        if op_code == OpCode::LOP_FORGPREP_NEXT { &["next", "pairs"] } else { &["ipairs"] };
                    let names = match generators[usize::from(a)] {
                        Generator::Import(aux) => import_names(aux, &string),
                        // Past constant 1023 an import cannot encode its name,
                        // so the compiler loads the builtin as a global.
                        Generator::Global(constant) => string(constant).map(|name| ([name, &[][..], &[][..]], 1)),
                        Generator::Unknown => None,
                    };
                    if let Some((names, count)) = names
                        && !paths.iter().any(|path| names_path(&names[..count], path))
                    {
                        return Err(format!(
                            "a loop prepared for {} iterates through another function ({}) at prototype {prototype}, pc {pc}",
                            paths[0],
                            dotted(&names[..count])
                        ));
                    }
                }
                // Runtime prototype identity cannot be reconstructed as a
                // truthiness test. Reject before lifting, even in permissive
                // mode, instead of silently changing which branch executes.
                Instruction::AD { op_code: OpCode::LOP_CMPPROTO, .. } => return Err(format!(
                    "unsupported runtime opcode CMPPROTO at prototype {prototype}, pc {pc}: runtime prototype identity has no faithful source predicate"
                )),
                // `object:name(...)` is the only syntax for NAMECALL; no other
                // call keeps its dispatch (a userdata's `__namecall`), its one
                // read of the object, or its frame. NAMECALLUDATA keeps a
                // userdata atom in the high half of its key.
                Instruction::BC { op_code: op_code @ (OpCode::LOP_NAMECALL | OpCode::LOP_NAMECALLUDATA), aux, .. } => {
                    let key = if op_code == OpCode::LOP_NAMECALLUDATA { aux & 0xFFFF } else { aux };
                    if !string(key).is_some_and(|name| std::str::from_utf8(name).is_ok_and(ast::valid_source_name)) {
                        return Err(format!(
                            "a method name no identifier spells (NAMECALL) at prototype {prototype}, pc {pc}"
                        ));
                    }
                }
                // With the standard environment a FASTCALL runs the builtin of
                // its id, otherwise the call after it: source names one function
                // for both, the builtin's.
                Instruction::BC {
                    op_code:
                        op_code @ (OpCode::LOP_FASTCALL
                        | OpCode::LOP_FASTCALL1
                        | OpCode::LOP_FASTCALL2
                        | OpCode::LOP_FASTCALL2K
                        | OpCode::LOP_FASTCALL3
                        | OpCode::LOP_FASTPCALL),
                    a,
                    c,
                    ..
                } => {
                    let paths = if op_code == OpCode::LOP_FASTPCALL {
                        [&["pcall"][..], &["xpcall"][..]].get(usize::from(a)).copied()
                    } else {
                        builtins::builtin_paths(a)
                    };
                    // A builtin named by compile options (the vector constructor)
                    // still needs a name source spells.
                    if let Some((names, count)) = fallback_import(&function.instructions, pc, usize::from(c))
                        .and_then(|aux| import_names(aux, &string))
                        && let names = &names[..count]
                        && !paths.map_or_else(
                            || names.iter().all(|name| std::str::from_utf8(name).is_ok_and(ast::valid_source_name)),
                            |paths| paths.iter().any(|path| names_path(names, path)),
                        )
                    {
                        return Err(format!(
                            "a builtin call names another function ({}) at prototype {prototype}, pc {pc}",
                            dotted(names)
                        ));
                    }
                }
                _ => {}
            }
            track_generators(&mut generators, instruction);
        }
        let spelled = function.constants.iter().all(|constant| match *constant {
            Constant::Number(value) => spelled_nan(value),
            Constant::VectorD(x, y, z, _) => [x, y, z].into_iter().all(spelled_nan),
            Constant::Vector(x, y, z, _) => [x, y, z].into_iter().all(spelled_component),
            _ => true,
        });
        if !spelled {
            return Err(format!("a NaN constant whose payload no source spelling makes, in prototype {prototype}"));
        }
    }
    Ok(())
}

fn validate_prototype_graph(
    functions: &[deserializer::function::Function],
    main: usize,
) -> Result<(), String> {
    if main >= functions.len() {
        return Err(format!(
            "malformed prototype graph: main prototype {main} is outside {} prototypes",
            functions.len()
        ));
    }

    // Build the graph from both the serialized child table and the closure
    // constructors that actually instantiate prototypes. DUPCLOSURE edges live
    // in Constant::Closure and are not represented by Function::functions.
    let mut adjacency = vec![Vec::new(); functions.len()];
    for (parent, function) in functions.iter().enumerate() {
        for &child in &function.functions {
            if child >= functions.len() {
                return Err(format!(
                    "malformed prototype graph: prototype {parent} references out-of-range child {child}"
                ));
            }
            adjacency[parent].push(child);
        }
        for instruction in &function.instructions {
            let crate::instruction::Instruction::AD { op_code, d, .. } = instruction else {
                continue;
            };
            if !matches!(
                op_code,
                crate::op_code::OpCode::LOP_NEWCLOSURE | crate::op_code::OpCode::LOP_DUPCLOSURE
            ) {
                continue;
            }
            let index = usize::try_from(*d).map_err(|_| {
                format!(
                    "malformed prototype graph: prototype {parent} has negative {op_code:?} index {d}"
                )
            })?;
            let child = match op_code {
                crate::op_code::OpCode::LOP_NEWCLOSURE => {
                    function.functions.get(index).ok_or_else(|| {
                        format!(
                            "malformed prototype graph: prototype {parent} NEWCLOSURE references out-of-range child-table index {index}"
                        )
                    })?;
                    // Every serialized child was already range-checked and
                    // added above. NEWCLOSURE validates the table slot but
                    // cannot add another graph edge; DUPCLOSURE still can.
                    continue;
                }
                crate::op_code::OpCode::LOP_DUPCLOSURE => {
                    match function.constants.get(index) {
                        Some(deserializer::constant::Constant::Closure(child)) => *child,
                        Some(_) => {
                            return Err(format!(
                                "malformed prototype graph: prototype {parent} DUPCLOSURE constant {index} is not a closure"
                            ));
                        }
                        None => {
                            return Err(format!(
                                "malformed prototype graph: prototype {parent} DUPCLOSURE references out-of-range constant {index}"
                            ));
                        }
                    }
                }
                _ => continue,
            };
            if child >= functions.len() {
                return Err(format!(
                    "malformed prototype graph: prototype {parent} closure constructor references out-of-range child {child}"
                ));
            }
            adjacency[parent].push(child);
        }
        adjacency[parent].sort_unstable();
        adjacency[parent].dedup();
    }

    // Validate every prototype, including unreachable ones, so malformed chunks
    // cannot become dangerous if a later pass changes traversal roots.
    let mut state = vec![0u8; functions.len()];
    for start in 0..functions.len() {
        if state[start] != 0 {
            continue;
        }
        state[start] = 1;
        let mut stack = vec![(start, 0usize)];
        while let Some((proto, next_child)) = stack.last_mut() {
            let children = &adjacency[*proto];
            if *next_child == children.len() {
                state[*proto] = 2;
                stack.pop();
                continue;
            }
            let parent = *proto;
            let child = children[*next_child];
            *next_child += 1;
            match state[child] {
                0 => {
                    state[child] = 1;
                    stack.push((child, 0));
                }
                1 => {
                    return Err(format!(
                        "malformed prototype graph: cycle from prototype {parent} to ancestor {child}"
                    ));
                }
                _ => {}
            }
        }
    }
    Ok(())
}

/// One script to decompile as part of a [`decompile_batch`] call.
pub struct BatchInput<'a> {
    /// Raw, already-base64-decoded Luau bytecode for this script.
    pub bytecode: &'a [u8],
    /// Per-script decode key (`op = op * key % 256`). 203 for Roblox client
    /// bytecode; 1 for unencoded Luau bytecode.
    pub encode_key: u8,
    /// Optional chunk name (used for naming + `require()`-path resolution).
    pub script_name: Option<&'a str>,
}

/// Decompile many scripts in one call, in parallel, preserving input order.
///
/// Each item is decompiled by the very same
/// [`try_decompile_bytecode_with_script_name`] the single-script path uses, so
/// every item's output is **byte-identical to decompiling that script on its
/// own**: that function resets the per-thread local-id counter at entry and gives
/// each of its functions a strided, lift-order-keyed id base, which makes its
/// output independent of the absolute ids and therefore of scheduling and of what
/// other items run concurrently. This is the same outer-parallel-over-items ×
/// inner-parallel-over-functions nesting the `decompile-folder` driver (`batch.rs`
/// → `try_decompile_bytecode_with_script_name`) already relies on for its
/// corpus-byte-identical guarantee.
///
/// Returns one `Result` per input, in input order: `Ok(source)` on success, or
/// `Err(reason)` if that one script failed to deserialize/decompile or panicked.
/// A failure (or panic) in one item never affects the others. Callers should
/// install the process-global quiet panic hook once up front via
/// [`install_quiet_panic_hook`].
pub fn decompile_batch(items: &[BatchInput<'_>]) -> Vec<Result<String, String>> {
    decompile_batch_with_options(items, DecompileOptions::default())
}

pub fn decompile_batch_with_options(
    items: &[BatchInput<'_>],
    options: DecompileOptions,
) -> Vec<Result<String, String>> {
    use rayon::prelude::*;
    let decompile = |item: &BatchInput<'_>| {
            // `try_decompile_bytecode_with_script_name` already catches per-function
            // panics internally; the outer guard here recovers the rarer panics in
            // lifting or the serial tail so one bad script can't poison the batch.
            // AssertUnwindSafe is sound because the only state the call mutates is
            // the per-thread id counter, and the next item on this worker calls
            // `reset_local_ids()` before minting any id (see `try_decompile_*`).
            let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                try_decompile_bytecode_with_options(
                    item.bytecode,
                    item.encode_key,
                    item.script_name,
                    options,
                )
            }));
            match caught {
                Ok(result) => result,
                Err(payload) => Err(format!("panicked: {}", panic_payload_message(payload.as_ref()))),
            }
        };
    // A diagnostic run must execute each requested item so traces/counters keep
    // their input cardinality. Ordinary batches can share immutable results for
    // identical complete contexts without waiting inside nested Rayon work.
    if items.len() < 2 || requires_fresh_decompilation() {
        return items.par_iter().map(decompile).collect();
    }
    let (representatives, slots, mut remaining) = batch_layout(items);
    let mut results = representatives.par_iter().map(|&index| Some(decompile(&items[index])))
        .collect::<Vec<_>>();
    slots.into_iter().map(|slot| {
        remaining[slot] -= 1;
        if remaining[slot] == 0 { results[slot].take().unwrap() }
        else { results[slot].as_ref().unwrap().clone() }
    }).collect()
}

/// Diagnostic side effects need one full execution per input. Kept shared with
/// the folder cache, whose artifact key already includes the semantic switch.
#[doc(hidden)]
pub fn requires_fresh_decompilation() -> bool {
    // Bare Wasm has no process environment; enumerating it panics. Worker Env
    // bindings are separate and are not mapped into std::env diagnostics.
    #[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
    { false }
    #[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
    {
        std::env::vars_os().any(|(name, _)| {
            let name = name.to_string_lossy().to_ascii_uppercase();
            (name.starts_with("MEDAL_") && name != "MEDAL_NO_SHARED_TAIL")
                || name == "DEINLINE_ANCHOR_TRACE"
        })
    }
}

fn batch_layout(items: &[BatchInput<'_>]) -> (Vec<usize>, Vec<usize>, Vec<usize>) {
    // Options, executable and semantic environment are constant for this call.
    // Borrow exact bytecode; hash collisions still require byte equality.
    let mut contexts = FxHashMap::default();
    let mut representatives = Vec::new();
    let mut slots = Vec::with_capacity(items.len());
    let mut remaining = Vec::new();
    for (index, item) in items.iter().enumerate() {
        let context = (item.bytecode, item.encode_key,
            item.script_name.and_then(ast::name_locals::script_module_hint));
        let slot = *contexts.entry(context).or_insert_with(|| {
            representatives.push(index);
            remaining.push(0);
            remaining.len() - 1
        });
        remaining[slot] += 1;
        slots.push(slot);
    }
    (representatives, slots, remaining)
}

/// Extract a human-readable message from a caught-panic payload (mirrors the
/// downcast ladder used inside the per-function decompile loop). Lives here in the
/// library (not the bin-only `decompile_core`) so [`decompile_batch`] can use it.
fn panic_payload_message(payload: &(dyn std::any::Any + Send)) -> String {
    if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else if let Some(s) = payload.downcast_ref::<&'static str>() {
        (*s).to_string()
    } else {
        "<non-string panic payload>".to_string()
    }
}

/// Produce an unmistakably unlowered marker for a CFG that neither the
/// readable structurer nor the certified state-machine fallback can prove
/// safe.  The marker is deliberately an invalid internal AST construct; the
/// final invariant in [`decompile_function`] detects it before output is
/// returned, so callers cannot mistake a failed function for an empty body.
fn unsupported_structuring_sentinel() -> ast::Block {
    let sentinel = ast::RcLocal::default();
    ast::Block::from(vec![
        ast::Comment::new(
            "control-flow structuring failed: unsupported certified fallback".to_string(),
        )
        .into(),
        ast::GenericForNext::new(
            vec![sentinel.clone()],
            sentinel.clone().into(),
            sentinel.clone(),
            sentinel,
        )
        .into(),
    ])
}

fn fallback_has_synthetic_control(fallback: &restructure::CertifiedFallback) -> bool {
    fallback.synthetic_locals.iter().any(|synthetic| {
        matches!(
            synthetic.role,
            restructure::SyntheticRole::ProgramCounter
                | restructure::SyntheticRole::DispatchSignal
                | restructure::SyntheticRole::DispatchExit
        )
    })
}

/// Select the only state-machine fallback through one policy-aware boundary.
/// Both initial proof rejection and residual-control recovery pass through
/// this boundary, so neither can bypass strict no-synthetic-control mode.
fn certified_fallback_for_policy(
    function: Function,
    locals_to_ignore: &FxHashSet<ast::RcLocal>,
    policy: ControlFlowOutputPolicy,
) -> Option<ast::Block> {
    let fallback =
        restructure::lift_certified_fallback_with_ignored_locals(function, locals_to_ignore)?;
    if policy == ControlFlowOutputPolicy::StrictNoSyntheticControl
        && fallback_has_synthetic_control(&fallback)
    {
        return None;
    }
    Some(fallback.block)
}

/// Diagnostic: dump every block and edge of a lifted CFG to stderr.
/// Enabled with `MEDAL_DUMP_CFG=1`; never used by production output.
fn debug_dump_cfg(function: &Function, stage: &str) {
    use petgraph::visit::EdgeRef;
    let mut out = String::new();
    out.push_str(&format!(
        "==== CFG dump [{stage}] id={} name={:?} entry={:?}
",
        function.id,
        function.name,
        function.entry()
    ));
    let mut nodes = function.graph().node_indices().collect::<Vec<_>>();
    nodes.sort();
    for node in nodes {
        out.push_str(&format!("-- block {}
", node.index()));
        if let Some(block) = function.block(node) {
            for statement in block.iter() {
                out.push_str(&format!("   {statement}
"));
            }
        }
        for edge in function.graph().edges(node) {
            out.push_str(&format!(
                "   -> {} [{:?}] args={:?}
",
                edge.target().index(),
                edge.weight().branch_type,
                edge.weight()
                    .arguments
                    .iter()
                    .map(|(p, a)| format!("{p} <- {a}"))
                    .collect::<Vec<_>>()
            ));
        }
    }
    eprint!("{out}");
}

/// Render one bytecode parameter type as a source annotation and a naming
/// hint.
///
/// Only exactly recoverable types are annotated: primitives, `Vector3` (the
/// Roblox host vector type), `buffer`, `thread` and the tagged host userdata
/// types whose names the chunk carries (`CFrame`, `Color3`, ...).  `table`,
/// `function` and untagged `userdata` lose their source spelling (`{T}`,
/// `(a) -> b`, `Player`) in bytecode, so they are not annotated; `function`
/// and the tagged types still contribute a naming hint.
fn parameter_type_from_bytecode(
    tag: u8,
    userdata_type_names: &[(u8, &[u8])],
) -> (Option<String>, Option<String>) {
    use deserializer::function::*;
    let optional = tag & LBC_TYPE_OPTIONAL_BIT != 0;
    let base = tag & !LBC_TYPE_OPTIONAL_BIT;
    let with_optional = |name: &str| {
        if optional {
            format!("{name}?")
        } else {
            name.to_string()
        }
    };
    match base {
        LBC_TYPE_NIL => (Some("nil".to_string()), None),
        LBC_TYPE_BOOLEAN => (Some(with_optional("boolean")), Some("flag".to_string())),
        LBC_TYPE_NUMBER => (Some(with_optional("number")), None),
        LBC_TYPE_STRING => (Some(with_optional("string")), None),
        LBC_TYPE_VECTOR => (Some(with_optional("Vector3")), Some("vector3".to_string())),
        // `buf`, not `buffer`: the `buffer` library global is almost always in
        // scope wherever a buffer value is, and would force a `buffer2` suffix.
        LBC_TYPE_BUFFER => (Some(with_optional("buffer")), Some("buf".to_string())),
        LBC_TYPE_THREAD => (Some(with_optional("thread")), Some("thread".to_string())),
        LBC_TYPE_FUNCTION => (None, Some("callback".to_string())),
        LBC_TYPE_TAGGED_USERDATA_BASE..LBC_TYPE_TAGGED_USERDATA_END => {
            let index = base - LBC_TYPE_TAGGED_USERDATA_BASE;
            let Some(name) = userdata_type_names
                .iter()
                .find(|(candidate, _)| *candidate == index)
                .map(|(_, name)| String::from_utf8_lossy(name))
            else {
                return (None, None);
            };
            let Some(hint) = userdata_type_hint(&name) else {
                return (None, None);
            };
            (Some(with_optional(&name)), Some(hint))
        }
        _ => (None, None),
    }
}

fn userdata_type_hint(name: &str) -> Option<String> {
    // Vector dimensions are semantic; the namer disambiguates them as vector2_2.
    Some(match name {
        "CFrame" => "cframe".to_string(),
        "Color3" => "color".to_string(),
        "Vector2" => "vector2".to_string(),
        "UDim2" | "UDim" => "udim".to_string(),
        "RaycastResult" => "raycastResult".to_string(),
        "NumberRange" => "range".to_string(),
        other => {
            let mut chars = other.chars();
            chars.next()?.to_lowercase().collect::<String>() + chars.as_str()
        }
    })
}

/// Typed locals need only a role hint. In particular, primitive annotations
/// such as `number?` and `string` must not be allocated just to discard them.
fn type_hint_from_bytecode(tag: u8, userdata_type_names: &[(u8, &[u8])]) -> Option<String> {
    use deserializer::function::*;
    match tag & !LBC_TYPE_OPTIONAL_BIT {
        LBC_TYPE_BOOLEAN => Some("flag".to_string()),
        LBC_TYPE_VECTOR => Some("vector3".to_string()),
        LBC_TYPE_BUFFER => Some("buf".to_string()),
        LBC_TYPE_THREAD => Some("thread".to_string()),
        LBC_TYPE_FUNCTION => Some("callback".to_string()),
        base @ LBC_TYPE_TAGGED_USERDATA_BASE..LBC_TYPE_TAGGED_USERDATA_END => {
            let index = base - LBC_TYPE_TAGGED_USERDATA_BASE;
            let (_, name) = userdata_type_names.iter().find(|(candidate, _)| *candidate == index)?;
            userdata_type_hint(&String::from_utf8_lossy(name))
        }
        _ => None,
    }
}

/// Per-parameter annotations and naming hints for one prototype, aligned
/// with its parameter registers (`self` included).  Both vectors are empty
/// when the prototype carries no signature or the signature does not match
/// the parameter count.
pub(crate) fn parameter_types_from_bytecode(
    type_info: Option<&deserializer::function::FunctionTypeInfo>,
    parameter_count: usize,
    userdata_type_names: &[(u8, &[u8])],
) -> (Vec<Option<String>>, Vec<Option<String>>) {
    let Some(info) = type_info else {
        return (Vec::new(), Vec::new());
    };
    if info.parameter_types.len() != parameter_count {
        return (Vec::new(), Vec::new());
    }
    info.parameter_types
        .iter()
        .map(|&tag| parameter_type_from_bytecode(tag, userdata_type_names))
        .unzip()
}

/// Naming hints for the prototype's typed local registers (`local v: Vector3`,
/// or a local the compiler inferred from a builtin such as `Vector3.new` /
/// `buffer.create` / `coroutine.create`).  Tags without a naming hint
/// (`number`, `string`, `table`, `any`) are dropped.  The register/PC ranges
/// are the compiler's own scope records, so the lifter can attribute each
/// hint to the exact definitions of that source local.
pub(crate) fn typed_local_hints_from_bytecode(
    type_info: Option<&deserializer::function::FunctionTypeInfo>,
    userdata_type_names: &[(u8, &[u8])],
) -> Vec<lifter::TypedLocalHint> {
    let Some(info) = type_info else {
        return Vec::new();
    };
    info.local_types
        .iter()
        .filter(|local| local.end_pc > local.start_pc)
        .filter_map(|local| {
            type_hint_from_bytecode(local.type_tag, userdata_type_names).map(|name| lifter::TypedLocalHint {
                register: local.register,
                start_pc: local.start_pc,
                end_pc: local.end_pc,
                name,
            })
        })
        .collect()
}

/// Diagnostic: dump the compiler-recorded type information of every
/// prototype (`MEDAL_DUMP_TYPES=1`).  One line per prototype:
/// `TYPES proto=<id> params=<n> sig=[tags] upvals=[tags] locals=<count>`,
/// followed by one `TYPES-LOCAL` line per typed local, then a
/// `TYPES-USERDATA` line listing the tagged userdata names of the chunk.
fn debug_dump_types(chunk: &deserializer::chunk::Chunk) {
    let mut out = String::new();
    for (id, function) in chunk.functions.iter().enumerate() {
        let Some(info) = function.type_info.as_ref() else {
            out.push_str(&format!(
                "TYPES proto={id} params={} sig=none\n",
                function.num_parameters
            ));
            continue;
        };
        out.push_str(&format!(
            "TYPES proto={id} params={} sig={:?} upvals={:?} locals={}\n",
            function.num_parameters,
            info.parameter_types,
            info.upvalue_types,
            info.local_types.len()
        ));
        for local in &info.local_types {
            out.push_str(&format!(
                "TYPES-LOCAL proto={id} tag={} reg={} pc={}..{}\n",
                local.type_tag, local.register, local.start_pc, local.end_pc
            ));
        }
    }
    out.push_str(&format!(
        "TYPES-USERDATA {:?}\n",
        chunk
            .userdata_type_names
            .iter()
            .map(|(index, name)| format!("{index}={}", String::from_utf8_lossy(name)))
            .collect::<Vec<_>>()
    ));
    eprint!("{out}");
}

/// A valid terminal block cannot gain CFG edges during SSA expression inlining.
/// Keep malformed/prestructured control on the ordinary cleanup path: a
/// trailing If can mutate its condition before legacy edge validation fails.
fn terminal_cleanup_block(function: &Function) -> Option<petgraph::stable_graph::NodeIndex> {
    if function.graph().node_count() != 1 || function.graph().edge_count() != 0 { return None; }
    let node = function.entry().as_ref().copied()?;
    let block = function.block(node)?;
    ast::telemetry::count("ssa_cleanup_terminal_eligible", 1);
    block.iter().enumerate().all(|(index, statement)| matches!(statement,
        ast::Statement::Assign(_) | ast::Statement::Call(_) | ast::Statement::MethodCall(_)
        | ast::Statement::SetList(_) | ast::Statement::Comment(_) | ast::Statement::Empty(_))
        || (index + 1 == block.len() && matches!(statement, ast::Statement::Return(_))))
        .then_some(node)
}

/// False is the original round/budget schedule, retained as an independent
/// test oracle. Specialization skips only topology/phi passes proved inert;
/// the SSA inliner still executes at its original point exactly once.
fn cleanup_ssa<const SPECIALIZE: bool>(
    function: &mut Function,
    local_to_group: &FxHashMap<ast::RcLocal, usize>,
    cells: &mut CellGroups,
    incoming_upvalue_ids: &FxHashSet<u64>,
    mut rounds_left: usize,
) -> bool {
    let mut changed = true;
    let mut dominator_cache = None;
    while changed {
        if rounds_left == 0 {
            return false;
        }
        rounds_left -= 1;
        changed = false;
        if SPECIALIZE && terminal_cleanup_block(function).is_some() {
            ast::telemetry::count("ssa_cleanup_terminal_admitted", 1);
            #[cfg(test)]
            SSA_CLEANUP_TERMINAL_ADMISSIONS.with(|count| count.set(count.get() + 1));
            ast::telemetry::count("ssa_cleanup_terminal_statements",
                function.blocks().next().unwrap().1.len() as u64);
            ptime!(F_SSA_INLINE);
            ssa::inline::inline_with_readonly_captures(function, local_to_group,
                cells.upvalue_to_group, cells.readonly_ids, Some(incoming_upvalue_ids));
            return true;
        }

        let dominators = dominator_cache.get_or_insert_with(|| {
            ptime!(F_SIMPLE_FAST);
            cfg::dominators::Dominators::new(function.graph(), function.entry().unwrap())
        });
        let topology_changed = {
            ptime!(F_STRUCTURE_JUMPS);
            structure_jumps(function, dominators)
        };
        changed |= topology_changed;

        {
            ptime!(F_SSA_INLINE);
            ssa::inline::inline_with_readonly_captures(function, local_to_group,
                cells.upvalue_to_group, cells.readonly_ids, Some(incoming_upvalue_ids));
        }

        let sc = {
            ptime!(F_STRUCTURE_CONDS);
            structure_conditionals_with_changes(function, &|local| cells.protected.contains(local))
        };
        if topology_changed || sc.topology_changed { dominator_cache = None; }
        if sc.changed
        // || {
        //     let post_dominators = post_dominators(function.graph_mut());
        //     structure_for_loops(&mut function, &dominators, &post_dominators)
        // }
        {
            changed = true;
        }
        let mut local_map = FxHashMap::default();
        // TODO: loop until returns false?
        let rp = {
            ptime!(F_REMOVE_PARAMS);
            ssa::construct::remove_unnecessary_params(
                function,
                &mut local_map,
                Some(cells.upvalue_to_group),
                Some(local_to_group),
            )
        };
        if rp {
            changed = true;
            cells.adopt_replacements(&local_map);
        }
        {
            ptime!(F_APPLY_MAP);
            ssa::construct::apply_local_map(function, local_map);
        }
    }
    true
}

/// The captured cells of a function as SSA cleanup sees them.
struct CellGroups<'a> {
    /// Each version of a cell, by its group root.
    upvalue_to_group: &'a mut IndexMap<ast::RcLocal, ast::RcLocal>,
    /// Versions no source-like allocation may reuse.
    protected: &'a mut FxHashSet<ast::RcLocal>,
    /// Versions of immutable incoming cells: nothing can change them.
    readonly_ids: &'a FxHashSet<u64>,
}

impl CellGroups<'_> {
    /// A captured cell's version replaced by a value of its register from
    /// outside the cell (the trivial phi `enabled = phi(flag, enabled)`
    /// becomes `flag`): that value now is the cell, so it joins the cell's
    /// group and protection. Otherwise later rounds treat it as a plain
    /// value, and the inliner folds a copy into it (`a = b`), making `a` and
    /// `b` one variable.
    fn adopt_replacements(&mut self, local_map: &FxHashMap<ast::RcLocal, ast::RcLocal>) {
        let mut adopted = local_map.iter().filter_map(|(from, to)| {
            let cell = self.upvalue_to_group.get(from)?;
            let mut to = to;
            while let Some(next) = local_map.get(to) {
                to = next;
            }
            (!self.upvalue_to_group.contains_key(to)).then(|| (to.clone(), cell.clone()))
        }).collect::<Vec<_>>();
        if adopted.is_empty() {
            return;
        }
        adopted.sort_by_key(|(local, _)| local.stable_id());
        for (local, cell) in adopted {
            self.protected.insert(local.clone());
            self.upvalue_to_group.entry(local).or_insert(cell);
        }
    }
}

/// The roots of the cells this function passes (`passed_roots`) that no
/// closure writes: every closure capturing one by reference leaves that
/// upvalue unassigned, and so does each closure it hands the upvalue on to
/// (`written_slots`, from `capture_effects`). Only this function's own
/// definitions, which SSA sees, then change such a cell.
fn unwritten_cells(
    function: &Function,
    upvalue_to_group: &IndexMap<ast::RcLocal, ast::RcLocal>,
    mut passed_roots: FxHashSet<ast::RcLocal>,
    written_slots: Option<&[Vec<bool>]>,
) -> FxHashSet<ast::RcLocal> {
    let Some(written_slots) = written_slots else { return FxHashSet::default() };
    for (_, block) in function.blocks() {
        for statement in block.iter() {
            statement.traverse_rvalues_ref(&mut |value| {
                let ast::RValue::Closure(closure) = value else { return };
                let prototype = closure.function.0.lock().bytecode_proto_id;
                for (slot, upvalue) in closure.upvalues.iter().enumerate() {
                    let ast::Upvalue::Ref(local) = upvalue else { continue };
                    let Some(cell) = upvalue_to_group.get(local) else { continue };
                    let assigned = prototype
                        .and_then(|prototype| written_slots.get(prototype)?.get(slot).copied())
                        .unwrap_or(true);
                    if assigned {
                        passed_roots.remove(cell);
                    }
                }
            });
        }
    }
    passed_roots
}


#[cfg(test)]
thread_local! {
    static SSA_CLEANUP_TERMINAL_ADMISSIONS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}


fn decompile_function(
    ast_function: Arc<Mutex<ast::Function>>,
    mut function: Function,
    upvalues_in: Vec<ast::RcLocal>,
    control_flow_policy: ControlFlowOutputPolicy,
    readonly_upvalues: &[bool],
    // Per prototype and upvalue slot, whether closures assign it
    // (`capture_effects`); `None` when that analysis refused.
    written_slots: Option<&[Vec<bool>]>,
    sharing: ast::coalesce_locals::Sharing,
    // In-place updates may print as one variable (`offset += 1`).
    live_self_updates: bool,
) -> (
    ByAddress<Arc<Mutex<ast::Function>>>,
    Vec<ast::RcLocal>,
    Option<DecompileDiagnostic>,
    Option<Box<cfg::provenance::FunctionTrace>>,
) {
    let function_identity = format!("p{}", function.id);
    function.minted_ids = ast::current_local_id();
    let (local_count, local_groups, upvalue_in_groups, upvalue_passed_groups) = {
        ptime!(F_SSA_CONSTRUCT);
        cfg::ssa::construct(&mut function, &upvalues_in)
    };
    if let Some(trace) = &mut function.provenance { trace.phase = "ssa_cleanup"; }
    // Every SSA version belonging to an incoming or passed-upvalue group
    // aliases a captured cell. Keep all of those identities protected
    // from source-like iterator/result-local allocation; protecting only the
    // original `upvalues_in` IDs misses versions introduced on a nested
    // closure's incoming edge and can let a loop register shadow that cell.
    // Passed groups are canonicalized to fresh dummy locals below, so allocate
    // those roots once and include the exact same IDs in the protected set.
    let passed_group_roots = upvalue_passed_groups
        .iter()
        .map(|_| ast::RcLocal::default())
        .collect::<Vec<_>>();
    // Only numeric IDs are retained: an effect certificate must not add AST
    // owners or alter the reference-count based reconstruction decisions.
    let readonly_roots = upvalues_in.iter().zip(readonly_upvalues)
        .filter_map(|(local, &readonly)| readonly.then_some(local.stable_id()))
        .collect::<FxHashSet<_>>();
    let readonly_capture_ids = upvalue_in_groups.iter()
        .filter(|(root, _)| readonly_roots.contains(&root.stable_id()))
        .flat_map(|(root, group)| std::iter::once(root).chain(group.iter()))
        .map(ast::RcLocal::stable_id).collect::<FxHashSet<_>>();
    // Every other local, including a cell passed to a child closure, is a
    // register of this function.
    let incoming_upvalue_ids = upvalue_in_groups.iter()
        .flat_map(|(root, group)| std::iter::once(root).chain(group.iter()))
        .map(ast::RcLocal::stable_id).collect::<FxHashSet<_>>();
    let mut protected_upvalue_locals = upvalue_in_groups
        .iter()
        .flat_map(|(root, group)| std::iter::once(root).chain(group.iter()))
        .chain(upvalue_passed_groups.iter().flat_map(|group| group.iter()))
        .chain(passed_group_roots.iter())
        .cloned()
        .collect::<FxHashSet<_>>();
    let mut local_capture_bindings = upvalue_passed_groups
        .iter()
        .flat_map(|group| group.iter())
        .chain(passed_group_roots.iter())
        .cloned()
        .collect::<FxHashSet<_>>();
    let passed_roots = passed_group_roots.iter().cloned().collect::<FxHashSet<_>>();
    let mut upvalue_to_group = upvalue_in_groups
        .into_iter()
        .chain(
            upvalue_passed_groups
                .into_iter()
                .zip(passed_group_roots)
                .map(|(group, root)| (root, group)),
        )
        .flat_map(|(i, g)| g.into_iter().map(move |u| (u, i.clone())))
        .collect::<IndexMap<_, _>>();
    // The SSA inliner still treats these as cells: this function writes
    // them, and every version is one variable once destructed.
    let unwritten_cells = unwritten_cells(&function, &upvalue_to_group, passed_roots, written_slots);
    // TODO: do we even need this?
    let local_to_group = local_groups
        .into_iter()
        .enumerate()
        .flat_map(|(i, g)| g.into_iter().map(move |l| (l, i)))
        .collect::<FxHashMap<_, _>>();
    {
        ptime!(F_PRESERVE);
        cfg::source_bindings::preserve_conditional_results(&function, &protected_upvalue_locals);
    }
    // TODO: REFACTOR: some way to write a macro that states
    // if cfg::ssa::inline results in change then structure_jumps, structure_compound_conditionals,
    // structure_for_loops and remove_unnecessary_params must run again.
    // if structure_compound_conditionals results in change then dominators and post dominators
    // must be recalculated.
    // etc.
    // the macro could also maybe generate an optimal ordering?
    if ast::env_flag!("MEDAL_DUMP_CFG") {
        eprintln!("CFG parameters id={} {:?}; capture groups {:?}", function.id,
            function.parameters.iter().map(ast::RcLocal::stable_id).collect::<Vec<_>>(),
            upvalue_to_group.iter().map(|(local, group)| (local.stable_id(), group.stable_id())).collect::<Vec<_>>());
        debug_dump_cfg(&function, "pre-inline");
    }
    // Each normal round consumes CFG nodes or phi transports. A size-derived
    // budget also bounds an accidental rewrite cycle without imposing a small
    // fixed limit on legitimate large functions.
    let rounds_left = (function.graph().node_count()
        + function.graph().edge_weights().map(|edge| edge.arguments.len()).sum::<usize>()
        + 1).saturating_mul(4).max(64);
    let mut cells = CellGroups {
        upvalue_to_group: &mut upvalue_to_group,
        protected: &mut protected_upvalue_locals,
        readonly_ids: &readonly_capture_ids,
    };
    if !cleanup_ssa::<true>(&mut function, &local_to_group, &mut cells, &incoming_upvalue_ids, rounds_left)
    {
        ast_function.lock().body = unsupported_structuring_sentinel();
        return (ByAddress(ast_function), upvalues_in, Some(DecompileDiagnostic {
            stage: "ssa_cleanup".into(), code: "rewrite_budget_exhausted".into(),
            function: function_identity, message: "CFG simplification exceeded its size-derived iteration budget".into(),
        }), function.provenance.take());
    }
    // Values that took a passed cell's place in cleanup are its versions too.
    let adopted_captures = upvalue_to_group.iter()
        .filter(|(local, cell)| local_capture_bindings.contains(*cell) && !local_capture_bindings.contains(*local))
        .map(|(local, _)| local.clone())
        .collect::<Vec<_>>();
    local_capture_bindings.extend(adopted_captures);
    // cfg::dot::render_to(&function, &mut std::io::stdout()).unwrap();
    if ast::env_flag!("MEDAL_DUMP_CFG") {
        debug_dump_cfg(&function, "pre-destruct");
    }
    if function.provenance.is_some() {
        cfg::provenance::record_selects(&mut function, "pre_destruct");
        let bindings = cfg::provenance::binding_ids(&function);
        let trace = function.provenance.as_mut().unwrap();
        trace.pre_destruct_bindings = bindings;
        trace.phase = "ssa_destruction";
    }
    {
        ptime!(F_DESTRUCT);
        ssa::Destructor::new(
            &mut function,
            upvalue_to_group,
            upvalues_in.iter().cloned().collect(),
            local_count,
        )
        .with_register_groups(&local_to_group)
        .with_unwritten_cells(&unwritten_cells)
        .with_live_self_updates(live_self_updates)
        .destruct();
    }
    // The orphans the SSA inliner kept aside go to the de-inliner, their
    // captures renamed as the body's locals.
    ast_function.lock().orphans = std::mem::take(&mut function.orphans);
    // Freeze the trace before speculative structuring clones the CFG. This
    // history contains IDs/strings only and must never keep locals alive.
    if function.provenance.is_some() {
        let bindings = cfg::provenance::binding_ids(&function);
        function.provenance.as_mut().unwrap().post_destruct_bindings = bindings;
    }
    let trace = function.provenance.take();
    // Destruction picks a member/root of each captured-cell group. None of
    // these SSA identities belongs to an incoming upvalue group.
    function.local_capture_bindings = local_capture_bindings;
    if ast::env_flag!("MEDAL_DUMP_CFG") {
        debug_dump_cfg(&function, "post-destruct");
    }
    // The proof-driven pass is read-only: it never mutates CFG nodes or nested
    // AST containers, so it can borrow the CFG for its proof. Keep the
    // original in an Option so the expensive recursive clone is created only
    // when source-like structuring actually rejects this function (or when a
    // later residual-control check needs a retry).
    let mut fallback_source = Some(function);
    // Source-like structuring may mint temporary export locals while proving
    // nested-loop live-outs.  If that speculative attempt is rejected, rewind
    // the per-function allocator before building the fallback so failed
    // speculation cannot perturb fallback names or local identity ordering.
    let source_like_id_base = ast::current_local_id();
    let source_like_protected_locals = upvalues_in
        .iter()
        .chain(fallback_source.as_ref().unwrap().parameters.iter())
        .chain(protected_upvalue_locals.iter())
        .cloned()
        .collect::<FxHashSet<_>>();
    let params;
    let is_variadic = fallback_source.as_ref().unwrap().is_variadic;
    let mut fallback_function = None;
    let mut used_certified_dispatcher = false;
    // A straight-line function is its own structure. Without a trace (whose
    // node origins record clones) its statements move out of the CFG instead
    // of being cloned; such a block can never need the control-flow fallback.
    let terminal_block = if trace.is_none() {
        restructure::take_terminal_single_block(fallback_source.as_mut().unwrap())
    } else { None };
    let took_terminal_block = terminal_block.is_some();
    let (mut lifted, used_source_like, source_like_rejection) = {
        ptime!(F_RESTRUCTURE);
        let source_like_attempt = match terminal_block {
            Some(block) => restructure::StructureAttempt::Structured(block),
            None => restructure::lift_source_like_attempt_borrowed_with_ignored_locals(
                fallback_source.as_ref().unwrap(),
                &source_like_protected_locals,
            ),
        };
        params = std::mem::take(&mut fallback_source.as_mut().unwrap().parameters);
        match source_like_attempt {
            restructure::StructureAttempt::Structured(block) => (block, true, None),
            rejection => {
                let rejection_description = match &rejection {
                    restructure::StructureAttempt::Unsupported => (
                        "source_like_unsupported".to_string(),
                        "source-like structurer has no proven representation".to_string(),
                    ),
                    restructure::StructureAttempt::Unsafe(reason) => (
                        format!("source_like_unsafe_{reason:?}"),
                        format!("source-like proof rejected: {reason}"),
                    ),
                    restructure::StructureAttempt::Structured(_) => unreachable!(),
                };
                if ast::env_flag!("MEDAL_DEBUG_RESTRUCTURE") {
                    let function = fallback_source.as_ref().unwrap();
                    eprintln!(
                        "source-like structuring rejected function id={} name={:?}: {:?}",
                        function.id, function.name, rejection
                    );
                }
                ast::set_local_id_base(source_like_id_base);
                // Preserve an untouched CFG before a fallback consumes the
                // original. This clone is paid
                // only on the uncommon source-like rejection path.
                let function = fallback_source.take().unwrap();
                fallback_function = Some(function.deep_clone());
                used_certified_dispatcher = true;
                let locals_to_ignore = upvalues_in.iter().chain(params.iter()).cloned().collect();
                let block =
                    certified_fallback_for_policy(function, &locals_to_ignore, control_flow_policy)
                        .unwrap_or_else(unsupported_structuring_sentinel);
                (block, false, Some(rejection_description))
            }
        }
    };
    {
        ptime!(F_SIMPLIFY_GOTOS);
        simplify_gotos(&mut lifted);
    }
    // Collapse cloned continuations before choosing lexical declarations.
    // Otherwise their shared SSA identities force branch-private temporaries
    // into a common ancestor, and late factoring leaves those declarations
    // stranded outside the helper bodies the de-inliner should recognize.
    {
        ptime!(F_FACTOR_TAILS);
        ast::factor_common_tails::factor_function_tails(&mut lifted, &source_like_protected_locals);
    }
    let coalesce_timer = prof::Timer::new(&prof::F_COALESCE);
    // Keep large source-like functions below Luau's 200-local source limit by
    // coalescing only proven-disjoint generated temporaries.  This pass is
    // deliberately after structuring/fallback selection and before
    // `name_locals`, so it cannot affect CFG proofs or declaration naming.
    // Exhaustion adapters were already placed from CFG edge ownership.
    // Neither nil-seed history nor a ForOrigin alone would prove their
    // ordering in a later AST rewrite.
    ast::coalesce_locals::coalesce_generated_locals_in_function(
        &mut lifted, &source_like_protected_locals, &params, &upvalues_in, sharing,
    );
    drop(coalesce_timer);
    let checks_timer = prof::Timer::new(&prof::F_CHECKS);
    let residual = ast::simplify_gotos::block_has_goto_or_label(&lifted)
        || ast::simplify_gotos::block_has_unlowered_control(&lifted);
    drop(checks_timer);
    if residual {
        let locals_to_ignore = upvalues_in.iter().chain(params.iter()).cloned().collect();
        let source_like_end_id = ast::current_local_id();
        if used_source_like {
            ast::set_local_id_base(source_like_id_base);
        }
        let fallback_function = fallback_function
            .or_else(|| fallback_source.take().map(|function| function.deep_clone()));
        if control_flow_policy == ControlFlowOutputPolicy::StrictNoSyntheticControl || took_terminal_block {
            debug_assert!(!took_terminal_block, "a straight-line block has no residual control flow");
            lifted = unsupported_structuring_sentinel();
        } else if let Some(fallback) = fallback_function.and_then(|function| {
            used_certified_dispatcher = true;
            certified_fallback_for_policy(function, &locals_to_ignore, control_flow_policy)
        }) {
            lifted = fallback;
        } else {
            // Never retain a partially structured block when the certified
            // fallback declines the graph. An unlowered marker makes the final
            // invariant fail closed instead of silently changing the program.
            lifted = unsupported_structuring_sentinel();
            // Keep the allocator above every id minted by either speculative
            // attempt so later cleanup passes cannot alias one of its locals.
            ast::set_local_id_base(source_like_end_id.max(ast::current_local_id()));
        }
    }
    if used_certified_dispatcher
        && control_flow_policy == ControlFlowOutputPolicy::StrictNoSyntheticControl
    {
        // The strict policy is intentionally fail-closed even if a later AST
        // pass happens to simplify the dispatcher into ordinary loops.  The
        // caller asked for proof that no synthetic control was needed, and
        // this function did not have that proof at the structuring boundary.
        lifted = unsupported_structuring_sentinel();
    }
    {
        ptime!(F_FLATTEN_GUARDS);
        flatten_guards(&mut lifted);
    }
    let block = Arc::new(lifted.into());
    {
        ptime!(F_DECLARE_LOCALS);
        LocalDeclarer::default().declare_locals(
            // TODO: why does block.clone() not work?
            Arc::clone(&block),
            &upvalues_in.iter().chain(params.iter()).cloned().collect(),
        );
    }
    {
        ptime!(F_HOIST);
        hoist_locals_for_gotos(&mut block.lock());
    }
    // General irreducible Relooper fallback runs after LocalDeclarer: its state
    // transitions cross synthetic loop iterations, so declarations live across
    // those transitions must already be known and can be hoisted outside exactly
    // that local dispatcher (without guessing parameters/upvalues).
    // A dispatcher introduced for an inner region can expose a now-local
    // direct-label set in its parent. Iterate to a fixed point so one pass
    // does not leave a validly lowerable residual label behind.
    while ast::simplify_gotos::structure_irreducible_dispatchers(&mut block.lock()) != 0 {}

    // Capture a typed reason at the function boundary. The final chunk-level
    // invariant still decides success/failure, but this preserves which
    // function and which proof stage produced the residual control flow.
    let diagnostic = {
        let body = block.lock();
        ast::simplify_gotos::function_tree_has_residual_control(&body)
        .then(|| DecompileDiagnostic {
            stage: "final_invariant".to_string(),
            code: source_like_rejection
                .as_ref()
                .map(|(code, _)| code.clone())
                .unwrap_or_else(|| "residual_control_flow".to_string()),
            function: function_identity,
            message: source_like_rejection
                .map(|(_, message)| message)
                .unwrap_or_else(|| {
                    "structured AST still contains an internal goto/label or loop marker"
                        .to_string()
                }),
        })
    };

    {
        let mut ast_function = ast_function.lock();
        ast_function.body = Arc::try_unwrap(block).unwrap().into_inner();
        ast_function.parameters = params;
        ast_function.is_variadic = is_variadic;
    }
    (ByAddress(ast_function), upvalues_in, diagnostic, trace)
}




fn collect_linked_upvalue_bindings(
    body: &mut ast::Block,
    linked_bindings: &mut BTreeMap<String, Vec<Vec<ast::RcLocal>>>,
) {
    for stat in &mut body.0 {
        stat.traverse_rvalues(&mut |rvalue| {
            if let ast::RValue::Closure(closure) = rvalue {
                let mut function = closure.function.lock();
                if let Some(function_id) = function.bytecode_function_id.clone() {
                    linked_bindings.entry(function_id).or_default().push(
                        closure
                            .upvalues
                            .iter()
                            .map(|upvalue| match upvalue {
                                ast::Upvalue::Copy(local) | ast::Upvalue::Ref(local) => {
                                    local.clone()
                                }
                            })
                            .collect(),
                    );
                }
                collect_linked_upvalue_bindings(&mut function.body, linked_bindings);
            }
        });
        match stat {
            ast::Statement::If(r#if) => {
                collect_linked_upvalue_bindings(&mut r#if.then_block.lock(), linked_bindings);
                collect_linked_upvalue_bindings(&mut r#if.else_block.lock(), linked_bindings);
            }
            ast::Statement::While(r#while) => {
                collect_linked_upvalue_bindings(&mut r#while.block.lock(), linked_bindings);
            }
            ast::Statement::Repeat(repeat) => {
                collect_linked_upvalue_bindings(&mut repeat.block.lock(), linked_bindings);
            }
            ast::Statement::NumericFor(numeric_for) => {
                collect_linked_upvalue_bindings(&mut numeric_for.block.lock(), linked_bindings);
            }
            ast::Statement::GenericFor(generic_for) => {
                collect_linked_upvalue_bindings(&mut generic_for.block.lock(), linked_bindings);
            }
            _ => {}
        }
    }
}



#[cfg(test)]
mod perf_bench {
    //! Opt-in timing harness: `SYNAPSE_DECOMPILE_BENCH` names a Luau bytecode
    //! file, `SYNAPSE_DECOMPILE_BENCH_ITERS` the repetition count (default 3).
    //! Run with `cargo test --release -p synapse-decompiler -- --ignored
    //! decompile_bench --nocapture`. Kept out of the default run: it needs an
    //! external script and reports wall-clock numbers, not assertions.

    #[test]
    #[ignore = "benchmark: set SYNAPSE_DECOMPILE_BENCH to a bytecode file"]
    fn decompile_bench() {
        let Ok(path) = std::env::var("SYNAPSE_DECOMPILE_BENCH") else { return };
        let bytecode = std::fs::read(&path).expect("read benchmark bytecode");
        let iterations: usize = std::env::var("SYNAPSE_DECOMPILE_BENCH_ITERS")
            .ok()
            .and_then(|value| value.parse().ok())
            .unwrap_or(3);
        let mut best = std::time::Duration::MAX;
        let mut source = String::new();
        for _ in 0..iterations {
            let start = std::time::Instant::now();
            source = crate::try_decompile_bytecode_with_options(
                &bytecode,
                1,
                Some("bench"),
                crate::DecompileOptions::default(),
            )
            .expect("benchmark decompiles");
            best = best.min(start.elapsed());
        }
        eprintln!(
            "bench {path}: best {best:?} over {iterations} runs, {} bytes source",
            source.len()
        );
        let source_path = std::env::var("SYNAPSE_DECOMPILE_BENCH_OUT")
            .unwrap_or_else(|_| format!("{path}.src"));
        std::fs::write(&source_path, &source).expect("write benchmark source");
        eprintln!("bench source: {source_path}");
        if std::env::var_os("MEDAL_PROF").is_some() {
            let mut phases = ast::prof::snapshot();
            phases.sort_by_key(|&(_, nanos)| std::cmp::Reverse(nanos));
            for (phase, nanos) in phases {
                if nanos != 0 {
                    eprintln!("  {phase:<28} {:>10.3} ms", nanos as f64 / 1e6);
                }
            }
        }
        if std::env::var_os("MEDAL_PROFILE_JSON").is_some() {
            crate::profile::write_json().expect("write profile json");
        }
    }
}
