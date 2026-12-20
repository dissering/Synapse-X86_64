//! Preserve prospective scalar helper binders before parallel child lifting.
//! The later AST matcher independently proves every accepted reconstruction.
use crate::{deserializer::{constant::Constant, function::Function}, instruction::Instruction, op_code::OpCode};
use rustc_hash::FxHashMap;

/// The last line the tables indexed by line read: past it, line info is
/// pathological (no source has 4M lines; forged bytecode may name any line
/// up to 2^31) and gives no evidence.
const LINE_LIMIT: usize = 4 * 1024 * 1024;

/// The most lines all the helpers' spans and code ranges may hold together,
/// for the same reason.
const SPAN_LIMIT: usize = 8 * 1024 * 1024;

pub(crate) fn retain(function: &Function, name: Option<&str>) -> bool {
    name.is_some_and(|name| name.len() <= 256 && ast::valid_source_name(name))
        && !function.is_vararg
        && function.num_upvalues == 0
        && function.num_parameters >= 1
        && scalar_body(&function.instructions)
}

/// For each prototype, whether line info shows its code inside another
/// prototype: Luau `-O2` inlined it there. A prototype's lines run from its
/// `linedefined` to the last line its own code has; a line belongs to the
/// innermost such span. A PC of one prototype on a line of another one's
/// span is that other one's code. On the first or last line of the span,
/// which the definer's own code may share (`t.f = function() ... end, g =
/// 1`, `task.spawn(function() ... end)`), it counts only as an operation the
/// function has itself, never as the creation, a move or a store of a
/// value, nor within an enclosing function's run of PCs on that line that
/// creates a closure. This only lets the SSA inliner keep a function's
/// binder for
/// the de-inliner ([`ast::Function::inlined_by_compiler`]); the de-inliner
/// still proves every call it rebuilds. Without line info nothing is.
/// O(lines spanned + PCs).
pub(crate) fn inlined_prototypes(functions: &[Function], lines: &[Vec<Option<u32>>]) -> Vec<bool> {
    let mut inlined = vec![false; functions.len()];
    let mut spans: Vec<Option<(u32, u32)>> = functions
        .iter()
        .zip(lines)
        .map(|(function, lines)| {
            let start = u32::try_from(function.line_defined).ok().filter(|&line| line != 0)?;
            let end = lines.iter().flatten().copied().max()?.max(start);
            Some((start, end))
        })
        .collect();
    enclose_children(functions, &mut spans);
    let Some(last) = spans.iter().flatten().map(|&(_, end)| end).max() else { return inlined };
    // Pathological line numbers would make the owner table large; such
    // input keeps every binder as before.
    if last as usize > LINE_LIMIT {
        return inlined;
    }
    let opcode_of = |instruction: &Instruction| match instruction {
        Instruction::BC { op_code, .. } | Instruction::AD { op_code, .. } | Instruction::E { op_code, .. } => *op_code,
    };
    // What a definer may write on those lines: the creation of the
    // function, moves and stores, its return.
    let shared = |opcode: OpCode| {
        matches!(
            opcode,
            OpCode::LOP_NEWCLOSURE | OpCode::LOP_DUPCLOSURE | OpCode::LOP_CAPTURE | OpCode::LOP_MOVE | OpCode::LOP_NOP
                | OpCode::LOP_SETTABLEKS | OpCode::LOP_SETTABLE | OpCode::LOP_SETTABLEN | OpCode::LOP_SETGLOBAL
                | OpCode::LOP_SETUPVAL | OpCode::LOP_RETURN | OpCode::LOP_PREPVARARGS | OpCode::LOP_COVERAGE
        )
    };
    // The operations each function has itself, one bit per opcode, read
    // where a first or last line needs them.
    let mut own: Vec<Option<[u64; 4]>> = vec![None; functions.len()];
    let mut owner = vec![u32::MAX; last as usize + 1];
    let mut order: Vec<usize> = (0..functions.len()).filter(|&p| spans[p].is_some()).collect();
    // Outer spans first, so an inner span overwrites the lines it holds.
    order.sort_by_key(|&p| {
        let (start, end) = spans[p].unwrap();
        (std::cmp::Reverse(end - start), p)
    });
    for &p in &order {
        let (start, end) = spans[p].unwrap();
        owner[start as usize..=end as usize].fill(p as u32);
    }
    for (caller, lines) in lines.iter().enumerate() {
        let instructions = &functions[caller].instructions;
        // For each PC, whether the run of consecutive PCs on its line
        // creates a closure: read once, where a first or last line needs it.
        let mut creating: Option<Vec<bool>> = None;
        let mut creating_at = |pc: usize| {
            creating.get_or_insert_with(|| {
                let mut creating = vec![false; lines.len()];
                let mut run = 0;
                while run < lines.len() {
                    let mut next = run + 1;
                    while next < lines.len() && lines[next] == lines[run] {
                        next += 1;
                    }
                    let creates = instructions.get(run..next).is_some_and(|run| {
                        run.iter().any(|instruction| matches!(opcode_of(instruction), OpCode::LOP_NEWCLOSURE | OpCode::LOP_DUPCLOSURE))
                    });
                    creating[run..next].fill(creates);
                    run = next;
                }
                creating
            })[pc]
        };
        for (pc, line) in lines.iter().enumerate() {
            let Some(line) = *line else { continue };
            let Some(&helper) = owner.get(line as usize) else { continue };
            if helper == u32::MAX || helper as usize == caller || inlined[helper as usize] {
                continue;
            }
            let helper = helper as usize;
            let Some((start, end)) = spans[helper] else { continue };
            let own_code = (start < line && line < end) || {
                let Some(opcode) = instructions.get(pc).map(opcode_of) else { continue };
                let bit = opcode as usize & 255;
                let bits = own[helper].get_or_insert_with(|| {
                    let mut bits = [0u64; 4];
                    for instruction in &functions[helper].instructions {
                        let opcode = opcode_of(instruction) as usize & 255;
                        bits[opcode / 64] |= 1 << (opcode % 64);
                    }
                    bits
                });
                let encloses = spans[caller].is_some_and(|(outer_start, outer_end)| outer_start <= start && end <= outer_end);
                !shared(opcode) && bits[bit / 64] & (1 << (bit % 64)) != 0 && !(encloses && creating_at(pc))
            };
            if own_code {
                if ast::env_flag!("MEDAL_TRACE_INLINED") {
                    eprintln!("INLINED helper=p{helper} start={start} end={end} caller=p{caller} pc={pc} line={line}");
                }
                inlined[helper] = true;
            }
        }
    }
    inlined
}

/// A function's span holds the functions written inside it: its own code
/// may end before theirs (`return activate("Garden", function() ... end)`,
/// whose last line is the literal's), and their lines are not its code.
fn enclose_children(functions: &[Function], spans: &mut [Option<(u32, u32)>]) {
    fn end_of(function: usize, functions: &[Function], spans: &mut [Option<(u32, u32)>], depth: usize) -> Option<u32> {
        let mut end = spans[function]?.1;
        if depth < 64 {
            for &child in &functions[function].functions {
                if child != function && let Some(child_end) = end_of(child, functions, spans, depth + 1) {
                    end = end.max(child_end);
                }
            }
        }
        if let Some((_, own)) = &mut spans[function] {
            *own = end;
        }
        Some(end)
    }
    for function in 0..functions.len() {
        end_of(function, functions, spans, 0);
    }
}

/// The inlined copies line info shows (plan E1, [`ast::deinline::evidence`]):
/// for each caller prototype, how many copies of each helper prototype its
/// code holds. A helper is every prototype with line info but the main one;
/// its span runs from its `linedefined` to the last line its code has.
///
/// Each PC of a caller is the innermost helper span holding its line, but
/// never the caller's own or one around it (the caller's own code), nor the
/// helper whose definition the caller writes on that helper's first line
/// (the closure creation, its captures and the store or move of it). A copy
/// starts at such a PC and goes on while the lines are lines the helper's
/// code has (a helper inlined inside it continues it), until a copy that
/// reached the helper's last line starts again at its first line (two copies
/// back to back). A helper whose code has one line only restarts where the
/// first operation of its own code comes again after the copy went past it
/// (two copies back to back again). Copies that
/// merge undercount, and split ones overcount, which only refuses matches.
/// `None` without line info. O(lines spanned + PCs · nesting depth).
pub(crate) fn inlined_copies(functions: &[Function], lines: &[Vec<Option<u32>>], main: usize) -> Option<ast::deinline::evidence::Copies> {
    use OpCode::*;
    let opcode_of = |instruction: &Instruction| match instruction {
        Instruction::BC { op_code, .. } | Instruction::AD { op_code, .. } | Instruction::E { op_code, .. } => *op_code,
    };
    // Each helper's span, its code's lines (sorted, distinct) and the first
    // of them inside the span, where a copy restarts; for a helper whose
    // code inside its span is one line, the operations on it in order.
    struct Helper {
        span: (u32, u32),
        lines: LineSet,
        first: u32,
        /// The line a copy ends on: the line of the helper's last
        /// instruction but its return, which a copy never has (a void
        /// helper's `RETURN` on its `end` line).
        last: u32,
        single: Option<Vec<u8>>,
        /// The operation kinds of the helper's own code on the lines a
        /// caller's code may share with it: its first line (code after
        /// `function f(...)` on that line) and the last line of its span
        /// (code after its `end`, or a nested function starting there).
        edge_kinds: [(u32, Vec<u8>); 2],
    }
    // An operation, by kind: the constant and register forms alike, a jump
    // or move none (an inlined copy adds and drops those).
    const LOAD: u8 = 10;
    let kind = |opcode: OpCode| -> Option<u8> {
        Some(match opcode {
            LOP_ADD | LOP_ADDK => 1,
            LOP_SUB | LOP_SUBK | LOP_SUBRK => 2,
            LOP_MUL | LOP_MULK => 3,
            LOP_DIV | LOP_DIVK | LOP_DIVRK => 4,
            LOP_MOD | LOP_MODK => 5,
            LOP_POW | LOP_POWK => 6,
            LOP_IDIV | LOP_IDIVK => 7,
            LOP_AND | LOP_ANDK => 8,
            LOP_OR | LOP_ORK => 9,
            LOP_LOADNIL | LOP_LOADB | LOP_LOADN | LOP_LOADK | LOP_LOADKX => LOAD,
            LOP_JUMPIFEQ | LOP_JUMPIFNOTEQ | LOP_JUMPIFLE | LOP_JUMPIFNOTLE | LOP_JUMPIFLT | LOP_JUMPIFNOTLT | LOP_JUMPXEQKNIL
            | LOP_JUMPXEQKB | LOP_JUMPXEQKN | LOP_JUMPXEQKS => 11,
            LOP_JUMPIF | LOP_JUMPIFNOT => 12,
            LOP_GETTABLE | LOP_GETTABLEKS | LOP_GETTABLEN => 13,
            LOP_SETTABLE | LOP_SETTABLEKS | LOP_SETTABLEN => 14,
            LOP_CALL | LOP_CALLFB => 15,
            LOP_MOVE | LOP_JUMP | LOP_JUMPBACK | LOP_JUMPX | LOP_NOP | LOP_COVERAGE | LOP_RETURN | LOP_FASTCALL
            | LOP_FASTCALL1 | LOP_FASTCALL2 | LOP_FASTCALL2K | LOP_FASTCALL3 => return None,
            other => 16 + (other as u8 & 127),
        })
    };
    // Every table below is indexed by line, or holds one bit per line of a
    // helper's code: pathological lines (forged line info) give no evidence
    // rather than tables as large as the lines they name.
    let mut code_lines = 0usize;
    for (id, (function, pcs)) in functions.iter().zip(lines).enumerate() {
        let Some((min, max)) = line_range(pcs) else { continue };
        if max as usize > LINE_LIMIT || function.line_defined > LINE_LIMIT {
            return None;
        }
        if id != main {
            code_lines += (max - min) as usize + 1;
            if code_lines > SPAN_LIMIT {
                return None;
            }
        }
    }
    let mut helpers: Vec<Option<Helper>> = Vec::with_capacity(functions.len());
    for (id, (function, pcs)) in functions.iter().zip(lines).enumerate() {
        if id == main {
            helpers.push(None);
            continue;
        }
        let Some(own) = LineSet::new(pcs) else {
            helpers.push(None);
            continue;
        };
        let start = u32::try_from(function.line_defined).ok()?;
        // A function whose code is all copies of helpers defined before it
        // (`return function(k) return frames(k) end`) has no line of its
        // own at or after its first: its span is that line alone.
        let own_end = own.max().max(start);
        let first = (start..=own_end).find(|&line| own.contains(line)).unwrap_or(start);
        let last = function
            .instructions
            .iter()
            .zip(pcs)
            .rev()
            .filter(|(instruction, _)| opcode_of(instruction) != LOP_RETURN)
            .find_map(|(_, line)| line.filter(|&line| line >= first))
            .unwrap_or(own_end);
        // The span ends where a copy can: on the last line of an operation
        // but a return, which a call written over several lines comes back
        // from (`Vector3.new(` with its arguments below). A void helper's
        // lone `RETURN` sits on its `end` line, which code after the `end`
        // shares (`end print("start")`): that code is the caller's, never a
        // copy.
        let end = function
            .instructions
            .iter()
            .zip(pcs)
            .filter(|(instruction, _)| opcode_of(instruction) != LOP_RETURN)
            .filter_map(|(_, line)| line.filter(|&line| line >= first))
            .max()
            .unwrap_or(last)
            .max(first);
        let single = (first == end).then(|| {
            let mut operations = Vec::new();
            let mut pc = 0;
            while let Some(instruction) = function.instructions.get(pc) {
                let opcode = opcode_of(instruction);
                if pcs.get(pc).copied().flatten() == Some(first) && let Some(kind) = kind(opcode) {
                    operations.push(kind);
                }
                pc += if opcode.has_aux() { 2 } else { 1 };
            }
            operations
        });
        let kinds_on = |line: u32| {
            let mut kinds = Vec::new();
            let mut pc = 0;
            while let Some(instruction) = function.instructions.get(pc) {
                let opcode = opcode_of(instruction);
                if pcs.get(pc).copied().flatten() == Some(line) && let Some(kind) = kind(opcode) {
                    kinds.push(kind);
                }
                pc += if opcode.has_aux() { 2 } else { 1 };
            }
            kinds
        };
        let edge_kinds = [(first, kinds_on(first)), (end, kinds_on(end))];
        helpers.push(Some(Helper { span: (start, end), lines: own, first, last, single, edge_kinds }));
    }
    // The helpers whose fully folded copies are counted (plan E2): one line
    // of arithmetic on parameters returning one value, and no constant load
    // of their own, so a number constant loaded on that line in a caller is
    // a whole copy whose computation the compiler folded.
    let folds: Vec<bool> = functions
        .iter()
        .zip(&helpers)
        .map(|(function, helper)| helper.as_ref().is_some_and(|helper| helper.single.is_some()) && folding_helper(function))
        .collect();
    let last = helpers.iter().flatten().map(|helper| helper.span.1).max()?;
    // Pathological spans would make the table large: no evidence then.
    let spanned: usize = helpers.iter().flatten().map(|helper| (helper.span.1 - helper.span.0) as usize + 1).sum();
    if spanned > SPAN_LIMIT {
        return None;
    }
    // Every line's helpers, innermost first (the narrowest span, then the
    // lowest prototype), as one flat table indexed by line.
    let mut starts = vec![0u32; last as usize + 2];
    for helper in helpers.iter().flatten() {
        let (start, end) = helper.span;
        for line in start..=end {
            starts[line as usize + 1] += 1;
        }
    }
    for line in 1..starts.len() {
        starts[line] += starts[line - 1];
    }
    let mut owners = vec![0u32; spanned];
    let mut filled = starts.clone();
    for (id, helper) in helpers.iter().enumerate() {
        let Some(helper) = helper else { continue };
        let (start, end) = helper.span;
        for line in start..=end {
            owners[filled[line as usize] as usize] = id as u32;
            filled[line as usize] += 1;
        }
    }
    // Each helper's span, read where every PC needs one.
    let spans: Vec<(u32, u32)> = helpers.iter().map(|helper| helper.as_ref().map_or((u32::MAX, 0), |helper| helper.span)).collect();
    let width = |id: u32| {
        let (start, end) = spans[id as usize];
        end - start
    };
    for line in 0..=last as usize {
        owners[starts[line] as usize..starts[line + 1] as usize].sort_unstable_by_key(|&id| (width(id), id));
    }
    let helper_at = |line: u32| -> &[u32] {
        match starts.get(line as usize..line as usize + 2) {
            Some(&[from, to]) => &owners[from as usize..to as usize],
            _ => &[],
        }
    };
    let definition = |opcode: OpCode| {
        matches!(opcode, LOP_NEWCLOSURE | LOP_DUPCLOSURE | LOP_CAPTURE | LOP_PREPVARARGS | LOP_SETTABLEKS | LOP_SETGLOBAL | LOP_SETUPVAL | LOP_MOVE)
    };
    let mut copies = ast::deinline::evidence::Copies::new(main);
    // The callers with a fully folded copy or a constant inside a copy,
    // whose constant references are counted once every copy is.
    let mut folded_callers: Vec<usize> = Vec::new();
    for (caller, pcs) in lines.iter().enumerate() {
        if pcs.is_empty() {
            continue;
        }
        let caller_id = caller as u32;
        let own = helpers[caller].as_ref().map(|helper| helper.span);
        let instructions = &functions[caller].instructions;
        let constants = &functions[caller].constants;
        // A number constant loaded at `pc` on a line of `owner`, a helper
        // whose copies fold: a fully folded copy of it, the whole copy,
        // inside a copy of `around` if that is another helper. Whether it
        // is one.
        let mut folded_any = false;
        // The number constants the instruction at `pc` refers to, inside a
        // copy of `outer` (and of `inner`, the helper whose code it is,
        // where that copy is inside the other one).
        let mut copied_any = false;
        let mut copy_refs = |copies: &mut ast::deinline::evidence::Copies, outer: u32, inner: Option<u32>, pc: usize| {
            let Some(instruction) = instructions.get(pc) else { return };
            instruction_numbers(instruction, constants, &mut |value| {
                for helper in std::iter::once(outer).chain(inner.filter(|&inner| inner != outer)) {
                    *copies.copy_refs.entry((caller_id, helper, value.to_bits())).or_default() += 1;
                }
                copied_any = true;
            });
        };
        let mut fold_copy = |copies: &mut ast::deinline::evidence::Copies, owner: u32, around: u32, pc: usize| -> bool {
            if !folds[owner as usize] {
                return false;
            }
            let Some(value) = instructions.get(pc).and_then(|instruction| loaded_number(instruction, constants)) else { return false };
            let entry = copies.constant_copies.entry((caller_id, owner, value.to_bits())).or_default();
            if owner == around {
                entry.outermost += 1;
            } else {
                entry.nested += 1;
            }
            folded_any = true;
            true
        };
        // For each PC, where the run of consecutive PCs on its line creates
        // a closure, whether it is in the statement defining the function
        // there (`Defining`) or after it (`After`). A closure some
        // instruction takes (a store, a call: a field, an argument, a
        // global function) is a statement the caller's code goes on in, the
        // whole run. A closure nothing takes is `local function f`, which
        // ends with its captures: what follows on the line is a one-line
        // helper written there inlined right below (`local function swap()
        // t = other return 1 end; local v = swap()`). Read once, where a
        // helper's first line needs it.
        #[derive(Clone, Copy, PartialEq)]
        enum Run {
            Plain,
            Defining,
            After,
        }
        // With the prototypes each run creates closures of, by its first PC.
        let creating: std::cell::OnceCell<(Vec<Run>, Vec<usize>, FxHashMap<usize, Vec<usize>>)> = std::cell::OnceCell::new();
        let runs = || {
            creating.get_or_init(|| {
                let mut creating = vec![Run::Plain; pcs.len()];
                let mut run_of = vec![0usize; pcs.len()];
                let mut made_in: FxHashMap<usize, Vec<usize>> = FxHashMap::default();
                let mut run = 0;
                while run < pcs.len() {
                    let mut next = run + 1;
                    while next < pcs.len() && pcs[next] == pcs[run] {
                        next += 1;
                    }
                    run_of[run..next].fill(run);
                    for pc in run..next {
                        let made = match instructions.get(pc) {
                            Some(Instruction::AD { op_code: LOP_NEWCLOSURE, d, .. }) => functions[caller].functions.get(*d as usize).copied(),
                            Some(Instruction::AD { op_code: LOP_DUPCLOSURE, d, .. }) => match constants.get(*d as usize) {
                                Some(Constant::Closure(child)) => Some(*child),
                                _ => None,
                            },
                            _ => None,
                        };
                        if let Some(made) = made {
                            made_in.entry(run).or_default().push(made);
                        }
                    }
                    let closure = (run..next).rev().find_map(|pc| match instructions.get(pc)? {
                        Instruction::AD { op_code: LOP_NEWCLOSURE | LOP_DUPCLOSURE, a, .. }
                        | Instruction::BC { op_code: LOP_NEWCLOSURE | LOP_DUPCLOSURE, a, .. } => Some((pc, *a)),
                        _ => None,
                    });
                    if let Some((at, register)) = closure {
                        let mut end = at + 1;
                        while end < next && instructions.get(end).is_some_and(|instruction| opcode_of(instruction) == LOP_CAPTURE) {
                            end += 1;
                        }
                        let takes = |instruction: &Instruction| match *instruction {
                            Instruction::BC { op_code: LOP_SETTABLEKS | LOP_SETTABLE | LOP_SETTABLEN | LOP_SETGLOBAL | LOP_SETUPVAL, a, .. } => a == register,
                            Instruction::BC { op_code: LOP_MOVE, b, .. } => b == register,
                            Instruction::BC { op_code: LOP_CALL, a, b, .. } => a < register && (b == 0 || register < a.saturating_add(b)),
                            _ => false,
                        };
                        let taken = (end..next).any(|pc| instructions.get(pc).is_some_and(|instruction| takes(instruction)));
                        let end = if taken { next } else { end.min(next) };
                        creating[run..end].fill(Run::Defining);
                        creating[end..next].fill(Run::After);
                    }
                    run = next;
                }
                (creating, run_of, made_in)
            })
        };
        let creating_at = |pc: usize| runs().0[pc];
        // Whether the run of `pc` creates a closure of `helper`: its code there
        // is the statement making the function, of whatever function's code
        // the run is (a copy of `setModelScale` makes its `pcall(function()
        // ... end)` on that one line).
        let creates = |pc: usize, helper: u32| {
            let (_, run_of, made_in) = runs();
            run_of.get(pc).and_then(|run| made_in.get(run)).is_some_and(|made| made.contains(&(helper as usize)))
        };
        // The prototype a closure instruction at `pc` makes.
        let made_at = |pc: usize| match instructions.get(pc) {
            Some(Instruction::AD { op_code: LOP_NEWCLOSURE, d, .. }) => functions[caller].functions.get(*d as usize).copied(),
            Some(Instruction::AD { op_code: LOP_DUPCLOSURE, d, .. }) => match constants.get(*d as usize) {
                Some(Constant::Closure(child)) => Some(*child),
                _ => None,
            },
            _ => None,
        };
        let last_code_line = pcs.iter().flatten().copied().max();
        // The innermost helper whose code this PC of the caller is. On a
        // helper's first line, a caller around it may have the statement
        // defining it (`self.conn = signal:Connect(function() ... end)`).
        let innermost = |line: u32, opcode: OpCode, pc: usize| {
            let owners = helper_at(line);
            // The caller's last `return`, on its last line, where only
            // functions written next to it start (`end, function() end)`):
            // its `end`.
            if opcode == LOP_RETURN
                && pc + 1 == instructions.len()
                && last_code_line == Some(line)
                && owners.iter().all(|&id| {
                    let (start, end) = spans[id as usize];
                    id == caller_id || start == line || own.is_some_and(|(own_start, own_end)| start <= own_start && own_end <= end)
                })
            {
                return None;
            }
            // The caller's own code: strictly inside its span, where only a
            // function nested in it, narrower, could come before it.
            if owners.first() == Some(&caller_id) && own.is_some_and(|(own_start, own_end)| own_start < line && line < own_end) {
                return None;
            }
            // The prototype a closure instruction makes: never a copy of
            // that helper, even inside a copy of the function defining it
            // (`local function pair(x) local function f() ... end ... end`
            // inlined: its NEWCLOSURE of `f` is no copy of `f`).
            let made = made_at(pc);
            owners.iter().copied().find(|&id| {
                let (start, end) = spans[id as usize];
                let defines = line == start && (own.is_none_or(|(own_start, _)| own_start <= start) || creates(pc, id));
                // On a line the caller may share with the helper, only an
                // operation the helper has on that line starts its copy (two
                // helpers on one line, code after `end`, a call whose run
                // a line splits), or a number load where the helper has
                // arithmetic there that a constant argument may have folded
                // (`local h = seed + 2166136261` copied as one constant). A
                // helper with no operation there (`return b, a`) is copied
                // as moves alone.
                let edge = helpers[id as usize].as_ref().and_then(|helper| {
                    helper.edge_kinds.iter().find(|(edge, _)| *edge == line).map(|(_, kinds)| kinds)
                });
                let shared_line_op = edge.is_none_or(|kinds| {
                    kind(opcode).map_or(kinds.is_empty(), |kind| kinds.contains(&kind))
                        || ((folds[id as usize] || kinds.iter().any(|kind| (1..=9).contains(kind)))
                            && instructions.get(pc).and_then(|instruction| loaded_number(instruction, constants)).is_some())
                });
                // After a `local function` on its own line, only an operation
                // the helper has there starts a copy: the caller's moves,
                // closes and returns go on on that line too.
                let after_definition = defines && creating_at(pc) == Run::After;
                let strict_op = !after_definition
                    || edge.is_some_and(|kinds| kind(opcode).is_some_and(|kind| kinds.contains(&kind)));
                // Its code is on lines it has code on: not the `function()`
                // line of a literal whose code starts below it, where the
                // call it is passed to stands (`promise:andThen(function()`).
                let code_line = helpers[id as usize].as_ref().is_some_and(|helper| helper.lines.contains(line));
                id != caller_id
                    && made != Some(id as usize)
                    && code_line
                    && shared_line_op
                    && strict_op
                    && !own.is_some_and(|(own_start, own_end)| start <= own_start && own_end <= end)
                    && !(defines
                        && match creating_at(pc) {
                            Run::Defining => true,
                            Run::After => false,
                            Run::Plain => definition(opcode),
                        })
            })
        };
        // The answer for the line of the PC before, where it holds for any
        // PC on that line: no helper, or one not starting on it (the
        // definition rules read the operation only on a helper's first line).
        let mut last_line: Option<(u32, Option<u32>)> = None;
        // The copy going on: its helper, the last of its lines reached, and
        // for a one-line helper, how many of its operations the copy passed.
        let mut current: Option<(u32, u32, usize, usize, bool)> = None;
        // The copies of other helpers going on inside `current`, alike,
        // outermost first ([`Copies::nested_copies`]).
        let mut nested: Vec<(u32, u32, usize, usize, bool)> = Vec::new();
        // The copy going on is one load of a constant, folded whole: the
        // next operation on the helper's line is another copy.
        let mut complete = false;
        // The function literals the caller made since its last statement
        // while no copy went on, and those of the copy going on
        // (`copy_literals`), made right before it (its arguments) or in it:
        // a helper calling one has its code inside the copy.
        let mut made_recently: Vec<u32> = Vec::new();
        let mut copy_literals: Vec<u32> = Vec::new();
        // An operation ending a statement of the caller's own.
        let ends_statement = |instruction: &Instruction| {
            matches!(instruction,
                Instruction::BC { op_code: LOP_SETTABLEKS | LOP_SETTABLE | LOP_SETTABLEN | LOP_SETGLOBAL | LOP_SETUPVAL | LOP_RETURN, .. }
                    | Instruction::BC { op_code: LOP_CALL, c: 1, .. }
                    | Instruction::AD { op_code: LOP_JUMP | LOP_JUMPBACK, .. }
                    | Instruction::E { op_code: LOP_JUMPX, .. })
        };
        // Where a one-line helper's copy goes on with the operation at `pc`
        // on its line: the operations it passed then, or `None` where the
        // copy went past the helper's first operation and that operation
        // comes again, on no value the instruction before it made, followed
        // by another of the helper's operations if it has more (a new copy,
        // perhaps with some folded away). Any other
        // operation is the copy's or the code using its value, which Luau
        // leaves on the helper's line (`if active(x) then`, `(c and ratio(a,
        // b) or ratio(b, a)) + 1`).
        // `began`: the operation of the helper the copy began with, which a
        // copy whose first operations the caller has no need of starts later
        // with (`random:NextNumber(a, b)` with `random` a local of the caller
        // has no `GETUPVAL`): that operation again begins another copy.
        let advance = |single: &[u8], passed: usize, began: usize, pc: usize| -> Option<usize> {
            let Some(here) = instructions.get(pc).and_then(|instruction| kind(opcode_of(instruction))) else { return Some(passed) };
            let passed = passed.min(single.len());
            let began = began.min(passed.saturating_sub(1));
            let first = single.get(began).copied();
            match single[passed..].iter().position(|&own| own == here) {
                Some(at) => Some(passed + at + 1),
                None if passed > 0 && first == Some(here) && reads_previous_result(instructions, pc) => Some(passed),
                None if passed > 0 && single.len() - began == 1 && first == Some(here) => None,
                None if passed > 0 && single.len() - began >= 2 && first == Some(here) => {
                    // The next operation on this line.
                    let mut next = pc + if opcode_of(&instructions[pc]).has_aux() { 2 } else { 1 };
                    let second = loop {
                        let Some(instruction) = instructions.get(next) else { break None };
                        if pcs.get(next).copied().flatten() != pcs[pc] {
                            break None;
                        }
                        let opcode = opcode_of(instruction);
                        // A load the helper has none of is an argument
                        // of the new copy (`v(nextNumber(-2, 2),
                        // nextNumber(-2, 2))`: its constants).
                        if let Some(kind) = kind(opcode).filter(|&kind| kind != LOAD || single[began + 1..].contains(&LOAD)) {
                            break Some(kind);
                        }
                        next += if opcode.has_aux() { 2 } else { 1 };
                    };
                    // Constant arguments may have folded operations away
                    // (`map(y, 50, 100, 0, 1)` loses `outMax - outMin`):
                    // any later operation of the helper will do.
                    if second.is_some_and(|second| single[began + 1..].contains(&second)) { None } else { Some(passed) }
                }
                None => Some(passed),
            }
        };
        // Whether the copy going on (`current` or `nested`) goes on with the
        // PC on `line`, then reaching it; `complete`: the copy is one
        // constant folded whole.
        let goes_on = |(helper, reached, passed, began, returned): &mut (u32, u32, usize, usize, bool), line: u32, pc: usize, complete: bool| {
            let copy = helpers[*helper as usize].as_ref().unwrap();
            if !copy.lines.contains(line) {
                return false;
            }
            let (start, end) = copy.span;
            let inside = start <= line && line <= end;
            // Back on its last line from the arguments below it, the copy
            // made its last operation (`Vector3.new(` written over several
            // lines): code of another helper after it is no part of it.
            if *returned && !inside {
                return false;
            }
            // Past its last operation, the helper's code is returns alone: a
            // line before it is another copy, its first lines perhaps folded
            // away (`jitter(x, 1.5)` right after `jitter(x, 3)`). So is the
            // helper's first operation again on its first line, after later
            // ones, where a copy's last lines folded away (`addComponent("Level",
            // "NumberValue")` with no `timeout` for `if timeout then`); a loop
            // closes on its header line with an operation of its own.
            let opening = copy.edge_kinds[0].1.first().copied();
            let again = line == copy.first
                && *reached > copy.first
                && opening.is_some()
                && instructions.get(pc).and_then(|instruction| kind(opcode_of(instruction))) == opening;
            let mut restarts = inside && ((*reached == copy.last && line < copy.last) || again);
            if let Some(single) = &copy.single
                && line == copy.first
            {
                match advance(single, *passed, *began, pc) {
                    Some(_) if complete && instructions.get(pc).is_some_and(|instruction| kind(opcode_of(instruction)).is_some()) => {
                        restarts = true
                    }
                    Some(next) => {
                        // A copy opening with loads of its own (constant
                        // arguments) begins with the first operation of the
                        // helper it has.
                        if *passed == 0 && next > 0 {
                            *began = next - 1;
                        }
                        *passed = next;
                    }
                    None => restarts = true,
                }
            }
            if !restarts && inside {
                *returned |= line == copy.last && *reached > copy.last;
                *reached = line;
            }
            !restarts
        };
        // The helper whose copy starts at `pc`, where a copy of `helper`
        // seems to: one inlining it whose own code there was all folded
        // away, so its copy opens with this one (`wobble(x, 3)` opening with
        // `jitter(x, 3)`, opening with `nextNumber(-3, 3)`). The code after
        // this copy on a line of such a helper, past its first, holding the
        // lines of the copy before, says so.
        // A copy of `helper` starting at the PC on `line`.
        let start_copy = |helper: u32, line: u32, pc: usize| {
            let copy = helpers[helper as usize].as_ref().unwrap();
            let passed = match &copy.single {
                Some(single) if line == copy.first => advance(single, 0, 0, pc).unwrap_or(0),
                _ => 0,
            };
            (helper, line, passed, passed.saturating_sub(1), false)
        };
        let enclosing = |helper: u32, pc: usize| {
            let mut outer = helper;
            let mut seen: Vec<u32> = Vec::new();
            let mut at = pc;
            // The copy of `helper` the walk starts in, while it goes on.
            let mut inner = pcs.get(pc).copied().flatten().map(|line| start_copy(helper, line, pc));
            while let (Some(instruction), Some(Some(line))) = (instructions.get(at), pcs.get(at).copied()) {
                let opcode = opcode_of(instruction);
                // Another copy of `helper` starting: the one the walk began in
                // was a call of its own (`trim(a); parse(b)`, `parse` opening
                // with its own copy of `trim`).
                if at > pc
                    && outer == helper
                    && helpers[helper as usize].as_ref().unwrap().lines.contains(line)
                    && let Some(state) = &mut inner
                    && !goes_on(state, line, at, false)
                {
                    break;
                }
                if !helpers[outer as usize].as_ref().unwrap().lines.contains(line) {
                    match innermost(line, opcode, at) {
                        Some(next)
                            if next != outer
                                && helpers[next as usize].as_ref().is_some_and(|copy| {
                                    // On its first line where its own code opens with
                                    // the copy just seen (`local text = trimString(value)`
                                    // first in `parseOptionalPositiveInteger`).
                                    let opens_with_seen = || {
                                        lines[next as usize].iter().flatten().next().is_some_and(|&first| {
                                            !(copy.span.0..=copy.span.1).contains(&first) && seen.contains(&first)
                                        })
                                    };
                                    (line > copy.first || (line == copy.first && opens_with_seen()))
                                        && line <= copy.span.1
                                        && seen.iter().all(|&seen| copy.lines.contains(seen))
                                }) =>
                        {
                            outer = next;
                        }
                        _ => break,
                    }
                }
                if !seen.contains(&line) {
                    seen.push(line);
                }
                at += if opcode.has_aux() { 2 } else { 1 };
            }
            outer
        };
        // Whether the PC on `line` may be code of `literal`: a line of its
        // code, where the PC does not make it (`finalize(resolve),
        // finalize(reject)`: the second copy opens making the literal).
        let literal_line = |literal: u32, line: u32, pc: usize| {
            made_at(pc) != Some(literal as usize) && helpers[literal as usize].as_ref().is_some_and(|copy| copy.lines.contains(line))
        };
        // The literal of `literals` whose code the PC on `line` is: the
        // innermost helper there, or else one with code on that line (a move
        // on a line the caller shares, a helper the literal inlined).
        let literal_at = |literals: &[u32], line: u32, opcode: OpCode, pc: usize| {
            if literals.is_empty() {
                return None;
            }
            match innermost(line, opcode, pc) {
                Some(inner) if literals.contains(&inner) => Some(inner),
                _ => literals.iter().copied().find(|&literal| literal_line(literal, line, pc)),
            }
        };
        let mut pc = 0;
        while pc < pcs.len() {
            let Some(instruction) = instructions.get(pc) else { break };
            let opcode = opcode_of(instruction);
            let step = if opcode.has_aux() { 2 } else { 1 };
            let made = made_at(pc).map(|made| made as u32);
            let Some(line) = pcs[pc] else {
                current = None;
                copy_literals.clear();
                pc += step;
                continue;
            };
            // A function literal of the copy going on, passed to its helper:
            // Luau inlined the helper's call of it into the copy, which goes
            // on after it (`activate("Shop", function() return
            // teleport("Emilia") end)`). Its code is a copy inside, with the
            // copies inlined in it.
            let mut through_literal = false;
            if let Some(state) = &mut current
                && (goes_on(state, line, pc, complete) || {
                    through_literal = nested.iter().any(|inner| copy_literals.contains(&inner.0) && literal_line(inner.0, line, pc))
                        || literal_at(&copy_literals, line, opcode, pc).is_some_and(|inner| inner != state.0);
                    through_literal
                })
            {
                let helper = state.0;
                // The copies of helpers inlined inside this one (its lines
                // have their helper innermost) go on as copies do, and the
                // code of a narrower helper starts another inside the
                // innermost of them (`keys` inlined in `forgetFolder`).
                let mut depth = 0;
                while depth < nested.len() && goes_on(&mut nested[depth], line, pc, false) {
                    depth += 1;
                }
                // A literal of the copy called inside a nested copy: that one
                // goes on after it ([`copy_literals`]).
                if depth < nested.len() {
                    if let Some(at) = nested.iter().rposition(|state| copy_literals.contains(&state.0))
                        && at > depth
                        && goes_on(&mut nested[at], line, pc, false)
                    {
                        depth = at + 1;
                    } else if literal_at(&copy_literals, line, opcode, pc).is_some_and(|inner| nested.iter().all(|state| state.0 != inner)) {
                        depth = nested.len();
                    }
                }
                nested.truncate(depth);
                let around = nested.last().map_or(helper, |state| state.0);
                let mut nested_in = nested.last().map(|state| state.0);
                if helper_at(line).first() != Some(&around) {
                    // Past the helper's own lines, a literal of the copy holds
                    // the code, and a narrower helper may be inlined in it.
                    let fresh = if through_literal {
                        [literal_at(&copy_literals, line, opcode, pc), innermost(line, opcode, pc)]
                    } else {
                        [innermost(line, opcode, pc).or_else(|| literal_at(&copy_literals, line, opcode, pc)), None]
                    };
                    for inner in fresh.into_iter().flatten() {
                        if inner == helper || nested.iter().any(|state| state.0 == inner) {
                            continue;
                        }
                        if ast::env_flag!("MEDAL_TRACE_COPIES") {
                            let around = nested.last().map_or(helper, |state| state.0);
                            eprintln!("NESTED caller=p{caller_id} outer=p{around} helper=p{inner} pc={pc} line={line} op={opcode:?}");
                        }
                        *copies.nested_copies.entry((caller_id, inner)).or_default() += 1;
                        nested.push(start_copy(inner, line, pc));
                        nested_in = Some(inner);
                    }
                } else if nested.is_empty() && fold_copy(&mut copies, helper, helper, pc) {
                    // Another copy, folded whole, right after one on the
                    // helper's line (`f(frames(k), frames(2))`): the helper's
                    // code loads no constant of its own.
                    *copies.copies.entry((caller_id, helper)).or_default() += 1;
                    complete = true;
                }
                if let Some(inner) = nested_in {
                    copies.present.insert((caller_id, inner));
                    for outer in std::iter::once(helper).chain(nested.iter().map(|state| state.0)).filter(|&outer| outer != inner) {
                        copies.nested.insert((caller_id, outer, inner));
                    }
                    fold_copy(&mut copies, inner, helper, pc);
                }
                copy_refs(&mut copies, helper, nested_in, pc);
                copy_literals.extend(made);
                pc += step;
                continue;
            }
            let found = match last_line {
                Some((seen, found)) if seen == line => found,
                _ => {
                    let found = innermost(line, opcode, pc);
                    let reusable = helper_at(line).iter().all(|&id| {
                        spans[id as usize].0 != line
                            && helpers[id as usize].as_ref().is_none_or(|helper| helper.edge_kinds.iter().all(|(edge, _)| *edge != line))
                    });
                    last_line = reusable.then_some((line, found));
                    found
                }
            };
            nested.clear();
            current = found.map(|inner| {
                let helper = enclosing(inner, pc);
                if ast::env_flag!("MEDAL_TRACE_COPIES") {
                    eprintln!("COPY caller=p{caller_id} helper=p{helper} pc={pc} line={line} op={opcode:?}");
                }
                *copies.copies.entry((caller_id, helper)).or_default() += 1;
                copies.present.insert((caller_id, helper));
                if inner != helper {
                    if ast::env_flag!("MEDAL_TRACE_COPIES") {
                        eprintln!("NESTED caller=p{caller_id} outer=p{helper} helper=p{inner} pc={pc} line={line} op={opcode:?}");
                    }
                    *copies.nested_copies.entry((caller_id, inner)).or_default() += 1;
                    copies.present.insert((caller_id, inner));
                    copies.nested.insert((caller_id, helper, inner));
                    nested.push(start_copy(inner, line, pc));
                }
                start_copy(helper, line, pc)
            });
            if current.is_some() {
                copy_literals = std::mem::take(&mut made_recently);
                copy_literals.extend(made);
            } else {
                copy_literals.clear();
                match made {
                    Some(made) => made_recently.push(made),
                    None if ends_statement(instruction) => made_recently.clear(),
                    None => {}
                }
            }
            // A copy folded whole is that one load: an operation after it on
            // the helper's line is another copy (`f(frames(2), frames(k))`).
            let opening = nested.last().map(|state| state.0);
            complete = match (current, opening) {
                (Some((helper, ..)), None) => fold_copy(&mut copies, helper, helper, pc),
                (Some((helper, ..)), Some(inner)) => {
                    fold_copy(&mut copies, inner, helper, pc);
                    false
                }
                _ => false,
            };
            if let Some((helper, ..)) = current {
                copy_refs(&mut copies, helper, opening, pc);
            }
            pc += step;
        }
        if folded_any || copied_any {
            folded_callers.push(caller);
        }
    }
    for caller in folded_callers {
        number_references(&functions[caller], |value| {
            *copies.constant_refs.entry((caller as u32, value.to_bits())).or_default() += 1;
        });
    }
    Some(copies)
}

/// Whether a helper's copies may fold whole to one constant (plan E2): a
/// fixed number of parameters, arithmetic on them (`n / 60`, `-(a + b)`;
/// `^` aside), and one value returned. Its own code then loads no
/// constant, so one loaded on its line in a caller is a whole copy.
fn folding_helper(function: &Function) -> bool {
    use OpCode::*;
    if function.is_vararg || function.num_parameters == 0 {
        return false;
    }
    let mut operations = 0;
    for instruction in &function.instructions {
        match instruction {
            Instruction::BC { op_code: LOP_RETURN, b: 2, .. } => {}
            Instruction::BC { op_code: LOP_MOVE | LOP_NOP, .. } | Instruction::AD { op_code: LOP_MOVE | LOP_NOP, .. } => {}
            Instruction::BC {
                op_code:
                    LOP_ADD | LOP_SUB | LOP_MUL | LOP_DIV | LOP_MOD | LOP_IDIV | LOP_ADDK | LOP_SUBK | LOP_MULK | LOP_DIVK
                    | LOP_MODK | LOP_IDIVK | LOP_SUBRK | LOP_DIVRK | LOP_MINUS,
                ..
            } => operations += 1,
            _ => return false,
        }
    }
    operations > 0
}

/// The number `instruction` loads into a register: `LOADN`, or `LOADK` and
/// `LOADKX` of a number constant.
fn loaded_number(instruction: &Instruction, constants: &[Constant]) -> Option<f64> {
    use OpCode::*;
    let index = match instruction {
        Instruction::AD { op_code: LOP_LOADN, d, .. } => return Some(f64::from(*d)),
        Instruction::AD { op_code: LOP_LOADK, d, .. } => usize::try_from(*d).ok()?,
        Instruction::BC { op_code: LOP_LOADKX, aux, .. } => *aux as usize,
        _ => return None,
    };
    match constants.get(index) {
        Some(Constant::Number(value)) => Some(*value),
        _ => None,
    }
}

/// Calls `found` with every number constant `function` refers to, once per
/// reference: loads (`LOADN`, `LOADK`, `LOADKX`), constant operands
/// (`ADDK`...`IDIVK`, `ANDK`, `ORK`, `SUBRK`, `DIVRK`), comparisons
/// (`JUMPXEQKN`), table indexes (`GETTABLEN`, `SETTABLEN`) and the values
/// of a `DUPTABLE` template. A `FASTCALL2K` constant is loaded again for
/// the call it stands before, and counted there.
fn number_references(function: &Function, mut found: impl FnMut(f64)) {
    for instruction in &function.instructions {
        instruction_numbers(instruction, &function.constants, &mut found);
    }
}

/// [`number_references`] of one instruction.
fn instruction_numbers(instruction: &Instruction, constants: &[Constant], found: &mut dyn FnMut(f64)) {
    use OpCode::*;
    let constant = |index: usize, found: &mut dyn FnMut(f64)| {
        if let Some(Constant::Number(value)) = constants.get(index) {
            found(*value);
        }
    };
    if let Some(value) = loaded_number(instruction, constants) {
        found(value);
        return;
    }
    {
        match instruction {
            Instruction::BC {
                op_code: LOP_ADDK | LOP_SUBK | LOP_MULK | LOP_DIVK | LOP_MODK | LOP_POWK | LOP_IDIVK | LOP_ANDK | LOP_ORK,
                c,
                ..
            } => constant(usize::from(*c), found),
            Instruction::BC { op_code: LOP_SUBRK | LOP_DIVRK, b, .. } => constant(usize::from(*b), found),
            Instruction::BC { op_code: LOP_GETTABLEN | LOP_SETTABLEN, c, .. } => found(f64::from(*c) + 1.0),
            Instruction::AD { op_code: LOP_JUMPXEQKN, aux, .. } => constant((*aux & 0x00FF_FFFF) as usize, found),
            Instruction::AD { op_code: LOP_DUPTABLE, d, .. } => {
                if let Ok(index) = usize::try_from(*d)
                    && let Some(Constant::TableWithConstants(entries)) = constants.get(index)
                {
                    for &(_, value) in entries {
                        if let Ok(value) = usize::try_from(value) {
                            constant(value, found);
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

/// The least and the last line of a prototype's code, `None` without lines.
fn line_range(lines: &[Option<u32>]) -> Option<(u32, u32)> {
    lines.iter().flatten().fold(None, |range, &line| match range {
        None => Some((line, line)),
        Some((min, max)) => Some((min.min(line), max.max(line))),
    })
}

/// The lines a prototype's code has, one bit per line from the least.
struct LineSet {
    min: u32,
    bits: Vec<u64>,
}

impl LineSet {
    /// `None` without lines.
    fn new(lines: &[Option<u32>]) -> Option<LineSet> {
        let (min, max) = line_range(lines)?;
        let mut bits = vec![0u64; ((max - min) as usize >> 6) + 1];
        for &line in lines.iter().flatten() {
            let at = (line - min) as usize;
            bits[at >> 6] |= 1 << (at & 63);
        }
        Some(LineSet { min, bits })
    }

    fn contains(&self, line: u32) -> bool {
        line.checked_sub(self.min).is_some_and(|at| {
            let at = at as usize;
            self.bits.get(at >> 6).is_some_and(|word| word & (1 << (at & 63)) != 0)
        })
    }

    /// The last line.
    fn max(&self) -> u32 {
        let (word, bits) = self.bits.iter().enumerate().rev().find(|(_, bits)| **bits != 0).expect("a line");
        self.min + (word as u32) * 64 + (63 - bits.leading_zeros())
    }
}

/// Whether the instruction at `pc` reads the register the instruction right
/// before it wrote: it uses that value rather than starting anew. Only the
/// operations a one-line helper's copy and the code using its value are
/// made of are told apart; any other says no.
fn reads_previous_result(instructions: &[Instruction], pc: usize) -> bool {
    use OpCode::*;
    let previous = match pc.checked_sub(1).and_then(|before| instructions.get(before)) {
        // The word before is the auxiliary word of the instruction before it.
        Some(Instruction::BC { op_code: LOP_NOP, .. }) => pc.checked_sub(2).and_then(|before| instructions.get(before)),
        other => other,
    };
    let written = match previous {
        Some(Instruction::BC { op_code, a, .. } | Instruction::AD { op_code, a, .. })
            if !matches!(
                op_code,
                LOP_JUMP | LOP_JUMPBACK | LOP_JUMPIF | LOP_JUMPIFNOT | LOP_JUMPIFEQ | LOP_JUMPIFNOTEQ | LOP_JUMPIFLE
                    | LOP_JUMPIFNOTLE | LOP_JUMPIFLT | LOP_JUMPIFNOTLT | LOP_JUMPXEQKNIL | LOP_JUMPXEQKB | LOP_JUMPXEQKN
                    | LOP_JUMPXEQKS | LOP_SETTABLE | LOP_SETTABLEKS | LOP_SETTABLEN | LOP_SETGLOBAL | LOP_SETUPVAL
                    | LOP_RETURN | LOP_NOP | LOP_COVERAGE
            ) =>
        {
            *a
        }
        _ => return false,
    };
    match instructions.get(pc) {
        Some(Instruction::BC { op_code, a, b, c, .. }) => match op_code {
            LOP_ADD | LOP_SUB | LOP_MUL | LOP_DIV | LOP_MOD | LOP_POW | LOP_IDIV | LOP_AND | LOP_OR => *b == written || *c == written,
            LOP_ADDK | LOP_SUBK | LOP_MULK | LOP_DIVK | LOP_MODK | LOP_POWK | LOP_IDIVK | LOP_ANDK | LOP_ORK | LOP_NOT | LOP_MINUS
            | LOP_LENGTH | LOP_GETTABLEKS | LOP_GETTABLEN | LOP_NAMECALL => *b == written,
            LOP_SUBRK | LOP_DIVRK => *c == written,
            LOP_GETTABLE => *b == written || *c == written,
            LOP_CALL | LOP_CALLFB => {
                let last = if *b == 0 { u8::MAX } else { a.saturating_add(*b - 1) };
                (*a..=last).contains(&written)
            }
            LOP_CONCAT => (*b..=*c).contains(&written),
            _ => false,
        },
        Some(Instruction::AD { op_code, a, aux, .. }) => match op_code {
            LOP_JUMPIF | LOP_JUMPIFNOT | LOP_JUMPXEQKNIL | LOP_JUMPXEQKB | LOP_JUMPXEQKN | LOP_JUMPXEQKS => *a == written,
            LOP_JUMPIFEQ | LOP_JUMPIFNOTEQ | LOP_JUMPIFLE | LOP_JUMPIFNOTLE | LOP_JUMPIFLT | LOP_JUMPIFNOTLT => {
                *a == written || *aux == written as u32
            }
            _ => false,
        },
        _ => false,
    }
}

fn scalar_body(instructions: &[Instruction]) -> bool {
    use OpCode::*;
    if instructions.len() > 128 { return false; }
    let mut operations = 0;
    let mut returns = 0;
    for instruction in instructions {
        let opcode = match instruction {
            Instruction::BC { op_code, .. } | Instruction::AD { op_code, .. }
            | Instruction::E { op_code, .. } => *op_code,
        };
        match opcode {
            LOP_RETURN => {
                if !matches!(instruction, Instruction::BC { b: 2, .. }) { return false; }
                returns += 1;
            }
            LOP_ADD | LOP_SUB | LOP_MUL | LOP_DIV | LOP_MOD | LOP_POW
            | LOP_ADDK | LOP_SUBK | LOP_MULK | LOP_DIVK | LOP_MODK | LOP_POWK
            | LOP_SUBRK | LOP_DIVRK | LOP_IDIV | LOP_IDIVK
            | LOP_AND | LOP_OR | LOP_ANDK | LOP_ORK | LOP_NOT | LOP_MINUS
            | LOP_JUMPIFEQ | LOP_JUMPIFLE | LOP_JUMPIFLT | LOP_JUMPIFNOTEQ
            | LOP_JUMPIFNOTLE | LOP_JUMPIFNOTLT | LOP_JUMPXEQKNIL
            | LOP_JUMPXEQKB | LOP_JUMPXEQKN | LOP_JUMPXEQKS => operations += 1,
            LOP_NOP | LOP_LOADNIL | LOP_LOADB | LOP_LOADN | LOP_LOADK
            | LOP_LOADKX | LOP_MOVE | LOP_JUMP | LOP_JUMPIF | LOP_JUMPIFNOT
            | LOP_JUMPX | LOP_COVERAGE => {}
            _ => return false,
        }
    }
    returns > 0 && operations >= 3
}

