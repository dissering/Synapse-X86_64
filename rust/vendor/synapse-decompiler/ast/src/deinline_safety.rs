//! Argument snapshots for call reconstruction. Local spelling and type hints
//! cannot prove that a cell stays unchanged during a reconstructed helper body.
use rustc_hash::{FxHashMap, FxHashSet};
use crate::{Block, LValue, Literal, RValue, Statement, Traverse, Upvalue};

#[derive(Default)]
pub(crate) struct CaptureSafety {
    references: FxHashSet<u64>,
    /// Locals assigned after their declaration, anywhere in the module.
    rebound: FxHashSet<u64>,
    /// [`Self::rebound`] by a statement: a loop variable its loop rebinds
    /// alone is one value through each iteration, where the closures
    /// capturing it are made and called.
    assigned: FxHashSet<u64>,
    /// Locals a function assigns as its upvalue: only those can change
    /// while their declaring function runs a call.
    closure_written: FxHashSet<u64>,
    captured: FxHashSet<u64>,
    /// Globals the module assigns somewhere.
    written_globals: FxHashSet<Vec<u8>>,
    /// The module names `getfenv` or `setfenv` (`_G.setfenv` too).
    dynamic_environment: bool,
    /// How the module reaches `debug.info`, which reads call frames.
    frames: FrameReads,
    /// The locals each function reads as upvalues, by its identity.
    upvalues: FxHashMap<usize, FxHashSet<u64>>,
    /// Shared function bodies whose closure occurrences disagree on incoming locals.
    ambiguous_upvalues: FxHashSet<usize>,
    /// Value captures read a snapshot, not a later value of the same SSA-coalesced local.
    copied_upvalues: FxHashMap<usize, FxHashSet<u64>>,
    /// When each local is written and copied, in statement order (see [`Self::copies_unchanged`]).
    copy_timing: FxHashMap<u64, CopyTiming>,
    /// Each function's closure: the function creating it, the order of that
    /// statement, and the loops around it there ([`Self::copies_agree_at`]).
    created: FxHashMap<usize, (Option<usize>, u32, usize)>,
    /// The order of the statement being walked, counting from the module's first.
    order: u32,
    statement_order: u32,
    /// The loops around it in its function: the loop statement's order, and
    /// the locals declared outside it that it writes.
    loops: Vec<(u32, Vec<u64>)>,
    /// Who may run a function that assigns a cell (see [`Self::private_writers`]).
    calls: CallGraph,
    visited: FxHashSet<usize>,
    nodes: usize,
    literal_bytes: usize,
    /// Read timing ignores literal contents and walks expression children iteratively.
    read_timing: bool,
    /// The caller guarantees that numbers will not be respelled through libraries.
    literal_numbers: bool,
    exhausted: bool,
}

/// Reads of the `debug` library, against those that only call `debug.info`
/// or fetch another member by name: any other use lets `debug.info` run
/// under another name.
#[derive(Default)]
struct FrameReads {
    library: u32,
    members: u32,
    info: u32,
    info_calls: u32,
    computed: bool,
    /// Some `debug.info` call reads which frames run ([`reads_frame_identity`]).
    read: bool,
    /// Some `debug.info` call may hand out a function (`f`), which can then
    /// run without its name.
    functions: bool,
    /// The functions making such a call that one more frame below them may
    /// change ([`reads_beyond_caller`]), by identity.
    callers: FxHashSet<usize>,
    /// The locals naming every function that reads call frames, itself or
    /// through another such call; `None` when one also runs otherwise.
    observers: Option<FxHashSet<u64>>,
}

/// How the module's functions reach each other, by function identity: what
/// tells whether code other than a named call may run a function.
#[derive(Default)]
struct CallGraph {
    /// Reads of each local, and those calling it by name (`f(...)`).
    reads: FxHashMap<u64, u32>,
    callee_reads: FxHashMap<u64, u32>,
    /// Per local, the argument positions (below 64) where a call of it the
    /// de-inliners did not rebuild passes a literal.
    literal_arguments: FxHashMap<u64, u64>,
    /// Each function's closure expressions, and the one local declarations
    /// bind them to (`local function f`), when every one of them does.
    closures: FxHashMap<usize, u32>,
    bound: FxHashMap<usize, (u32, Option<u64>)>,
    /// The functions assigning each cell, and those calling each local.
    writers: FxHashMap<u64, FxHashSet<usize>>,
    callers: FxHashMap<u64, FxHashSet<usize>>,
    /// The function declaring each local (`None`: the chunk). A call it
    /// makes runs on its own activation's cells, never on another's.
    declared_in: FxHashMap<u64, Option<usize>>,
    private_writers: std::cell::RefCell<FxHashMap<u64, Option<std::rc::Rc<FxHashSet<u64>>>>>,
}

/// How much a census traversal records: [`SHAPE`] only its size, depth and
/// literal bounds; [`CAPTURES`] also captured locals and upvalues; [`FULL`]
/// everything [`CaptureSafety::new`] answers.
const SHAPE: u8 = 0;
const CAPTURES: u8 = 1;
const FULL: u8 = 2;

/// A local's writes against the closures capturing it, within its declaring
/// function: every copy holds its final value when no write follows a
/// capture. A loop runs again, so in a loop the local outlives, writes count
/// at its end and captures at its start.
struct CopyTiming {
    owner: Option<usize>,
    loop_depth: usize,
    last_write: Option<u32>,
    /// Every write, as the orders it may run between.
    writes: Vec<(u32, u32)>,
    first_capture: u32,
    /// Written by another function, or a loop variable: no order holds.
    unordered: bool,
}

impl CopyTiming {
    fn unordered() -> Self {
        Self { owner: None, loop_depth: 0, last_write: None, writes: Vec::new(), first_capture: u32::MAX, unordered: true }
    }
}

impl CaptureSafety {
    pub(crate) fn new(body: &Block) -> Self {
        let mut result = Self::default();
        result.block::<FULL, 200_000>(&body.0, 0, &FxHashSet::default(), None);
        result.visited.clear();
        result.frames.observers = result.frame_observers();
        result
    }

    /// The captures alone: which locals closures capture, and each function's
    /// upvalues. Only [`Self::uncaptured`], [`Self::register_of`] and [`Self::upvalue_of`] are
    /// answered; the traversal and its budget are the full census's, so
    /// [`Self::complete`] agrees with [`Self::new`] on the same body.
    pub(crate) fn captures(body: &Block) -> Self {
        let mut result = Self::default();
        result.block::<CAPTURES, 200_000>(&body.0, 0, &FxHashSet::default(), None);
        result.visited.clear();
        result
    }

    /// Capture identities and writes with the same bounds as read timing.
    pub(crate) fn writes_for_read_timing(body: &Block) -> Self {
        let mut result = Self { read_timing: true, ..Default::default() };
        result.block::<FULL, 200_000>(&body.0, 0, &FxHashSet::default(), None);
        result.visited.clear();
        result
    }

    /// Helper admission only needs the census's size/depth/literal bounds.
    /// Reuse the exact traversal without building capture or call-graph facts,
    /// and stop as soon as the helper's smaller node limit is exceeded.
    pub(crate) fn helper_within_shape_budget(body: &Block) -> bool {
        let mut result = Self::default();
        result.block::<SHAPE, 2048>(&body.0, 0, &FxHashSet::default(), None);
        !result.exhausted
    }

    /// [`FrameReads::observers`]: from each function calling `debug.info`,
    /// to the functions calling it by name, as long as each is only ever
    /// called by its one name (see [`Self::private_writers`]).
    fn frame_observers(&self) -> Option<FxHashSet<u64>> {
        let calls = &self.calls;
        let mut pending: Vec<usize> = self.frames.callers.iter().copied().collect();
        let mut seen = FxHashSet::default();
        let mut names = FxHashSet::default();
        while let Some(function) = pending.pop() {
            if !seen.insert(function) {
                continue;
            }
            let &(declarations, name) = calls.bound.get(&function)?;
            let name = name?;
            let called_only = calls.reads.get(&name).copied().unwrap_or(0)
                == calls.callee_reads.get(&name).copied().unwrap_or(0);
            if declarations != calls.closures.get(&function).copied().unwrap_or(0)
                || self.rebound.contains(&name)
                || !called_only
            {
                return None;
            }
            names.insert(name);
            pending.extend(calls.callers.get(&name).into_iter().flatten().copied());
        }
        Some(names)
    }

    /// The locals naming every function that may assign `cell`, directly or
    /// by calling one that does, when each such function is only ever called
    /// by that name: then nothing but a call `f(...)` of one of them changes
    /// `cell` while an expression runs. `None` when one may run otherwise
    /// (passed as a value, stored, returned, rebound), so any call or
    /// metamethod might.
    fn private_writers(&self, cell: u64) -> Option<std::rc::Rc<FxHashSet<u64>>> {
        // `debug.info(1, "f")` hands out the running function itself.
        if self.exhausted || self.frames.functions || self.call_frames_untracked() {
            return None;
        }
        let calls = &self.calls;
        if let Some(known) = calls.private_writers.borrow().get(&cell) {
            return known.clone();
        }
        let home = calls.declared_in.get(&cell).copied().flatten();
        let result = (|| {
            let mut functions: FxHashSet<usize> = calls.writers.get(&cell).cloned().unwrap_or_default();
            let mut pending: Vec<usize> = functions.iter().copied().collect();
            let mut names = FxHashSet::default();
            while let Some(function) = pending.pop() {
                let &(declarations, name) = calls.bound.get(&function)?;
                let name = name?;
                let called_only = calls.reads.get(&name).copied().unwrap_or(0)
                    == calls.callee_reads.get(&name).copied().unwrap_or(0);
                if declarations != calls.closures.get(&function).copied().unwrap_or(0)
                    || self.rebound.contains(&name)
                    || !called_only
                {
                    return None;
                }
                if names.insert(name) {
                    for &caller in calls.callers.get(&name).into_iter().flatten() {
                        if Some(caller) != home && functions.insert(caller) {
                            pending.push(caller);
                        }
                    }
                }
            }
            Some(std::rc::Rc::new(names))
        })();
        calls.private_writers.borrow_mut().insert(cell, result.clone());
        result
    }

    /// Whether evaluating a value may change `local`: a local no function
    /// assigns as its upvalue never does; one only named functions assign
    /// does by a call of one of them ([`Self::private_writers`]); any other
    /// by any call or metamethod ([`crate::effects::may_write_capture`]).
    pub(crate) fn may_change(&self, local: &crate::RcLocal) -> impl Fn(&RValue) -> bool + '_ {
        let writers = if self.closure_written(local) {
            self.private_writers(local.stable_id())
        } else {
            Some(Default::default())
        };
        move |value: &RValue| match &writers {
            Some(names) => !names.is_empty() && calls_any(value, names),
            None => crate::effects::may_write_capture(value),
        }
    }

    /// Whether no code assigns `local` after its declaration: every read of
    /// it, by value or through a cell, sees the value it was declared with.
    pub(crate) fn never_reassigned(&self, local: &crate::RcLocal) -> bool {
        !self.exhausted && !self.rebound.contains(&local.stable_id())
    }

    /// The helper's by-value captures still agree with reads at a call site:
    /// no write to them follows a closure capturing them ([`CopyTiming`]).
    pub(crate) fn copies_unchanged(&self, function: usize) -> bool {
        !self.exhausted && self.copied_upvalues.get(&function).is_none_or(|locals| locals.iter().all(|local| {
            !self.assigned.contains(local) || self.copy_timing.get(local).is_some_and(|timing| {
                !timing.unordered && timing.last_write.is_none_or(|write| write < timing.first_capture)
            })
        }))
    }

    /// [`Self::copies_unchanged`] at one site, in `site`'s function: the
    /// helper's copies agree with the site's own when no write runs between
    /// the two closures' creation in the function declaring the local. A
    /// site there itself reads the local directly, and one in a closure
    /// capturing it by reference reads it whenever that runs: those keep the
    /// module-wide proof.
    pub(crate) fn copies_agree_at(&self, helper: usize, site: Option<usize>) -> bool {
        if self.copies_unchanged(helper) {
            return true;
        }
        !self.exhausted && self.copied_upvalues.get(&helper).is_none_or(|locals| locals.iter().all(|local| {
            if !self.assigned.contains(local) {
                return true;
            }
            let Some(timing) = self.copy_timing.get(local).filter(|timing| !timing.unordered) else { return false };
            if timing.last_write.is_none_or(|write| write < timing.first_capture) {
                return true;
            }
            let (Some(helper), Some(site)) = (self.creation_in(Some(helper), *local, timing), self.creation_in(site, *local, timing)) else {
                return false;
            };
            let (low, high) = (helper.min(site), helper.max(site));
            !timing.writes.iter().any(|&(start, end)| start < high && end > low)
        }))
    }

    /// The order of the statement creating `function`'s closure, or the one
    /// around it, in `timing`'s function, when it is created there once and
    /// every closure on the way copies `local`.
    fn creation_in(&self, mut function: Option<usize>, local: u64, timing: &CopyTiming) -> Option<u32> {
        while function != timing.owner {
            let identity = function?;
            if self.calls.closures.get(&identity) != Some(&1)
                || !self.copied_upvalues.get(&identity).is_some_and(|copied| copied.contains(&local))
            {
                return None;
            }
            let &(owner, order, loop_depth) = self.created.get(&identity)?;
            if owner == timing.owner {
                return (loop_depth == timing.loop_depth).then_some(order);
            }
            function = owner;
        }
        None
    }

    fn declare(&mut self, local: u64, owner: Option<usize>) {
        let loop_depth = self.loops.len();
        self.copy_timing.entry(local)
            .and_modify(|timing| timing.unordered = true)
            .or_insert(CopyTiming { owner, loop_depth, last_write: None, writes: Vec::new(), first_capture: u32::MAX, unordered: false });
    }

    fn written(&mut self, local: u64, owner: Option<usize>, order: u32) {
        let timing = self.copy_timing.entry(local).or_insert_with(CopyTiming::unordered);
        if timing.owner != owner {
            timing.unordered = true;
        } else if let Some((_, written)) = self.loops.get_mut(timing.loop_depth) {
            written.push(local);
        } else {
            timing.last_write = timing.last_write.max(Some(order));
            timing.writes.push((order, order));
        }
    }

    fn captured_at(&mut self, local: u64, owner: Option<usize>) {
        let order = self.statement_order;
        let timing = self.copy_timing.entry(local).or_insert_with(CopyTiming::unordered);
        // A capture inside another function runs after its creator's own one.
        if timing.owner == owner {
            let order = self.loops.get(timing.loop_depth).map_or(order, |(start, _)| *start);
            timing.first_capture = timing.first_capture.min(order);
        }
    }

    /// Walk a loop's body: its writes to locals declared outside it count at its end.
    fn loop_body<const FACTS: u8, const NODE_LIMIT: usize>(&mut self, statements: &[Statement], depth: usize, upvalues: &FxHashSet<u64>, owner: Option<usize>) {
        if FACTS >= FULL { self.loops.push((self.statement_order, Vec::new())); }
        self.block::<FACTS, NODE_LIMIT>(statements, depth, upvalues, owner);
        if FACTS >= FULL && let Some((start, written)) = self.loops.pop() {
            for local in written {
                if let Some(timing) = self.copy_timing.get_mut(&local) {
                    timing.last_write = timing.last_write.max(Some(self.order));
                    timing.writes.push((start, self.order));
                }
            }
        }
    }

    pub(crate) fn uncaptured(&self, local: &crate::RcLocal) -> bool {
        !self.exhausted && !self.captured.contains(&local.stable_id())
    }

    pub(crate) fn complete(&self) -> bool { !self.exhausted }

    /// Whether a call of `callee` the de-inliners did not rebuild may pass a
    /// literal as argument `index` (an exhausted census may).
    pub(crate) fn literal_argument(&self, callee: &crate::RcLocal, index: usize) -> bool {
        self.exhausted || index >= 64
            || self.calls.literal_arguments.get(&callee.stable_id()).is_some_and(|bits| bits & 1 << index != 0)
    }

    /// The full census saw each function body once. Required before using
    /// ordinary tree walkers that do not track repeated closure identities.
    pub(crate) fn unique_function_bodies(&self) -> bool {
        !self.exhausted && self.calls.closures.values().all(|&occurrences| occurrences == 1)
    }

    /// A census that knows nothing, as one past its budget.
    #[cfg(test)]
    pub(crate) fn exhausted_for_tests() -> Self {
        Self { exhausted: true, ..Self::default() }
    }

    /// `debug.info` (or the whole library, or a function calling it) may run
    /// under another name, so no code can be shown free of it.
    pub(crate) fn call_frames_untracked(&self) -> bool {
        let frames = &self.frames;
        self.exhausted
            || frames.computed
            || frames.library > frames.members
            || frames.info > frames.info_calls
            || frames.observers.is_none()
    }

    /// Whether running `statements` reads call frames: a `debug.info` call
    /// in them, or a call of a local function that makes one, itself or
    /// through others. Moved into a helper, that code runs a frame deeper. A
    /// closure's body runs in a frame of its own wherever it is created.
    ///
    /// `error(message, level)` reads no frame that matters: its level only
    /// picks the position prefixed to a string message, and a position is
    /// not part of what a decompile keeps (no output line keeps its number
    /// either). A helper raising with level 2 is rebuilt like any other.
    pub(crate) fn reads_frames(&self, statements: &[Statement]) -> bool {
        statements.iter().any(|statement| {
            crate::deinline::stmt_rvalues(statement).into_iter().any(|value| self.value_reads_frames(value))
                || match statement {
                    Statement::If(node) => {
                        self.reads_frames(&node.then_block.lock().0) || self.reads_frames(&node.else_block.lock().0)
                    }
                    Statement::While(node) => self.reads_frames(&node.block.lock().0),
                    Statement::Repeat(node) => self.reads_frames(&node.block.lock().0),
                    Statement::NumericFor(node) => self.reads_frames(&node.block.lock().0),
                    Statement::GenericFor(node) => self.reads_frames(&node.block.lock().0),
                    _ => false,
                }
        })
    }

    /// [`Self::reads_frames`] of one value.
    pub(crate) fn value_reads_frames(&self, value: &RValue) -> bool {
        calls_debug_info(value)
            || self.frames.observers.as_ref().is_some_and(|names| !names.is_empty() && calls_any(value, names))
    }

    /// Whether some function assigns `local` as its upvalue: then a call
    /// made while its declaring function runs may change it.
    pub(crate) fn closure_written(&self, local: &crate::RcLocal) -> bool {
        self.exhausted || self.closure_written.contains(&local.stable_id())
    }

    /// A module that reads `getfenv`/`setfenv` can give a function its own
    /// globals, so the same code in a helper and in its caller may mean
    /// different things. Luau neither inlines nor imports in such a module.
    pub(crate) fn dynamic_environment(&self) -> bool { self.exhausted || self.dynamic_environment }

    /// A global path no code the script runs can change and whose read
    /// cannot raise, so it may be read at any point: a builtin global
    /// (`print`, `workspace`) or a member of a fixed library table
    /// (`math.clamp`, `Vector2.new`), never assigned in the module, in a
    /// module with a fixed environment. Luau's own builtin calls assume the
    /// same (README, "Output and validation"). Any other path is a read of a
    /// table someone may write (`Shared.x`, `Foo.new`, `script.Parent`), of a
    /// global another chunk may set, or one that may raise ([`import_cannot_raise`]).
    pub(crate) fn constant_import(&self, value: &RValue) -> bool {
        !self.dynamic_environment()
            && import_root(value).is_some_and(|(name, _)| !self.written_globals.contains(name))
            && import_cannot_raise(value)
    }

    pub(crate) fn nodes(&self) -> usize { self.nodes }

    /// Whether `local`, read in `function` (`None`: the chunk), is one of its
    /// registers, which Luau reads where an operation uses it; an upvalue is
    /// fetched (GETUPVAL) before.
    pub(crate) fn register_of(&self, local: &crate::RcLocal, function: Option<usize>) -> bool {
        !self.exhausted
            && function.is_none_or(|function| {
                self.upvalues.get(&function).is_some_and(|upvalues| !upvalues.contains(&local.stable_id()))
            })
    }

    /// A known incoming local with the same capture identities at every closure
    /// occurrence; union membership alone cannot prove an eager GETUPVAL read.
    pub(crate) fn upvalue_of(&self, local: &crate::RcLocal, function: Option<usize>) -> bool {
        !self.exhausted && function.is_some_and(|function| {
            !self.ambiguous_upvalues.contains(&function)
                && self.upvalues.get(&function).is_some_and(|upvalues| upvalues.contains(&local.stable_id()))
        })
    }

    pub(crate) fn with_literal_numbers(mut self, literal_numbers: bool) -> Self {
        self.literal_numbers = literal_numbers;
        self
    }

    pub(crate) fn literal_numbers(&self) -> bool { self.literal_numbers }

    pub(crate) fn stable(&self, value: &RValue) -> bool {
        match value {
            RValue::Literal(crate::Literal::Nil | crate::Literal::Boolean(_) | crate::Literal::String(_)) => true,
            RValue::Literal(crate::Literal::Number(n)) => self.literal_numbers || (n.is_finite()
                && n.abs().to_bits() != std::f64::consts::PI.to_bits()),
            // Bytecode vector constants are values, not constructor lookups.
            RValue::Literal(crate::Literal::Vector(x, y, z)) => [x, y, z].iter().all(|n| n.is_finite()),
            RValue::Literal(crate::Literal::VectorD(x, y, z)) => [x, y, z].iter().all(|n| n.is_finite()),
            // A cell shared by reference changes only through an assignment
            // after its declaration. One a nested closure re-captures from
            // its parent (`LCT_UPVAL`) is a reference to a cell that, written
            // once, never changes: each activation and loop iteration
            // declares a fresh one.
            RValue::Local(local) => {
                !self.exhausted
                    && !(self.references.contains(&local.stable_id()) && self.rebound.contains(&local.stable_id()))
            }
            _ => false,
        }
    }

    /// Whether reading `value` in `function` (`None`: the chunk) gives the
    /// same value across any call: it is [`stable`], or a register of that
    /// function no closure assigns. A call does not run the activation it
    /// is made from, the only code writing such a local; read as an upvalue
    /// it may change, its declaring activation resumed as a coroutine.
    pub(crate) fn stable_at(&self, value: &RValue, function: Option<usize>) -> bool {
        self.stable(value)
            || matches!(value, RValue::Local(local)
                if !self.closure_written.contains(&local.stable_id()) && self.register_of(local, function))
    }

    /// A read the code a call runs cannot change: a literal, a local [`stable`]
    /// here, or a [`constant_import`].
    pub(crate) fn unchanged_by_calls(&self, value: &RValue) -> bool {
        matches!(value, RValue::Literal(_)) || self.stable(value) || self.constant_import(value)
    }

    fn spend<const NODE_LIMIT: usize>(&mut self, depth: usize) -> bool {
        self.nodes += 1;
        if depth >= 128 || self.nodes > NODE_LIMIT { self.exhausted = true; }
        !self.exhausted
    }

    /// `upvalues`: the locals the function owning `statements` reads as
    /// upvalues; `owner`: its identity (`None`: the chunk).
    fn block<const FACTS: u8, const NODE_LIMIT: usize>(&mut self, statements: &[Statement], depth: usize, upvalues: &FxHashSet<u64>, owner: Option<usize>) {
        for statement in statements {
            if !self.spend::<NODE_LIMIT>(depth) { return; }
            // Check wide containers before Traverse allocates their root list.
            let width = match statement {
                Statement::Assign(s) => s.left.len().saturating_mul(2).saturating_add(s.right.len()),
                Statement::Return(s) => s.values.len(),
                Statement::Call(s) => s.arguments.len(),
                Statement::MethodCall(s) => s.arguments.len(),
                Statement::SetList(s) => s.values.len(),
                Statement::GenericFor(s) => s.res_locals.len().saturating_add(s.right.len()),
                _ => 0,
            };
            if width > 200_000usize.saturating_sub(self.nodes) { self.exhausted = true; return; }
            let statement_order = self.order + 1;
            self.order = statement_order;
            self.statement_order = statement_order;
            if FACTS >= FULL {
                match statement {
                    Statement::NumericFor(node) => { self.rebound.insert(node.counter.stable_id()); }
                    Statement::GenericFor(node) => {
                        self.rebound.extend(node.res_locals.iter().map(crate::RcLocal::stable_id));
                    }
                    Statement::Call(call) => self.call(call, owner),
                    // `local function f` / `local f = function`: the closure's name.
                    Statement::Assign(assign) if assign.prefix => {
                        for left in &assign.left {
                            if let LValue::Local(local) = left {
                                self.calls.declared_in.insert(local.stable_id(), owner);
                                self.declare(local.stable_id(), owner);
                            }
                        }
                        if let ([LValue::Local(name)], [RValue::Closure(closure)]) = (assign.left.as_slice(), assign.right.as_slice()) {
                            let identity = triomphe::Arc::as_ptr(&closure.function.0) as usize;
                            let entry = self.calls.bound.entry(identity).or_insert((0, Some(name.stable_id())));
                            entry.0 += 1;
                            if entry.1 != Some(name.stable_id()) {
                                entry.1 = None;
                            }
                        }
                    }
                    _ => {}
                }
            }
            if FACTS >= FULL && let Statement::Assign(assign) = statement {
                for left in &assign.left {
                    match left {
                        LValue::Global(global) => {
                            self.written_globals.insert(global.0.clone());
                        }
                        // `math.foo = f` replaces a library member.
                        LValue::Index(index) => {
                            let mut base = &*index.left;
                            while let RValue::Index(inner) = base {
                                base = &inner.left;
                            }
                            if let RValue::Global(global) = base {
                                self.written_globals.insert(global.0.clone());
                            }
                        }
                        LValue::Local(local) if !assign.prefix => {
                            self.rebound.insert(local.stable_id());
                            self.assigned.insert(local.stable_id());
                            // NEWCLOSURE stores the closure before running its
                            // captures, so `f = function() f() end` captures the new `f`.
                            let self_capture = matches!(assign.right.as_slice(), [RValue::Closure(closure)]
                                if assign.left.len() == 1 && closure.upvalues.iter().any(|capture|
                                    matches!(capture, Upvalue::Ref(captured) | Upvalue::Copy(captured) if captured == local)));
                            self.written(local.stable_id(), owner, statement_order - u32::from(self_capture));
                            if upvalues.contains(&local.stable_id()) {
                                self.closure_written.insert(local.stable_id());
                                if let Some(owner) = owner {
                                    self.calls.writers.entry(local.stable_id()).or_default().insert(owner);
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
            match statement {
                Statement::If(s) => {
                    self.block::<FACTS, NODE_LIMIT>(&s.then_block.lock().0, depth + 1, upvalues, owner);
                    self.block::<FACTS, NODE_LIMIT>(&s.else_block.lock().0, depth + 1, upvalues, owner);
                }
                Statement::While(s) => self.loop_body::<FACTS, NODE_LIMIT>(&s.block.lock().0, depth + 1, upvalues, owner),
                Statement::Repeat(s) => self.loop_body::<FACTS, NODE_LIMIT>(&s.block.lock().0, depth + 1, upvalues, owner),
                Statement::NumericFor(s) => self.loop_body::<FACTS, NODE_LIMIT>(&s.block.lock().0, depth + 1, upvalues, owner),
                Statement::GenericFor(s) => self.loop_body::<FACTS, NODE_LIMIT>(&s.block.lock().0, depth + 1, upvalues, owner),
                _ => {}
            }
            if self.exhausted { return; }
            self.statement_order = statement_order;
            crate::deinline::visit_stmt_rvalues(statement, &mut |value| {
                self.value::<FACTS, NODE_LIMIT>(value, depth + 1, owner);
                !self.exhausted
            });
            if self.exhausted { return; }
        }
    }

    /// A call by a local's name, made in `owner`.
    fn call(&mut self, call: &crate::Call, owner: Option<usize>) {
        if let RValue::Local(callee) = call.value.as_ref() {
            *self.calls.callee_reads.entry(callee.stable_id()).or_default() += 1;
            if call.rebuilt.is_none() {
                let literals = call.arguments.iter().take(64).enumerate()
                    .filter(|(_, argument)| matches!(argument, RValue::Literal(_)))
                    .fold(0u64, |bits, (index, _)| bits | 1 << index);
                *self.calls.literal_arguments.entry(callee.stable_id()).or_default() |= literals;
            }
            if let Some(owner) = owner {
                self.calls.callers.entry(callee.stable_id()).or_default().insert(owner);
            }
        }
    }

    fn value<const FACTS: u8, const NODE_LIMIT: usize>(&mut self, value: &RValue, depth: usize, owner: Option<usize>) {
        if !self.read_timing {
            self.value_node::<FACTS, NODE_LIMIT>(value, depth, owner);
            if !self.exhausted && !matches!(value, RValue::Closure(_)) {
                value.visit_rvalues(&mut |child| {
                    self.value::<FACTS, NODE_LIMIT>(child, depth + 1, owner);
                    !self.exhausted
                });
            }
            return;
        }
        let mut pending = vec![value];
        while let Some(value) = pending.pop() {
            self.value_node::<FACTS, NODE_LIMIT>(value, depth, owner);
            if self.exhausted { return; }
            if matches!(value, RValue::Closure(_)) { continue; }
            let start = pending.len();
            value.visit_rvalues(&mut |child| {
                if pending.len() >= NODE_LIMIT.saturating_sub(self.nodes) {
                    self.exhausted = true;
                    return false;
                }
                pending.push(child);
                true
            });
            if self.exhausted { return; }
            // Keep the original census order, including shared closure occurrences.
            pending[start..].reverse();
        }
    }

    fn value_node<const FACTS: u8, const NODE_LIMIT: usize>(&mut self, value: &RValue, depth: usize, owner: Option<usize>) {
        if !self.spend::<NODE_LIMIT>(depth) { return; }
        let width = match value {
            RValue::Table(s) => s.0.len().saturating_mul(2),
            RValue::Call(s) | RValue::Select(crate::Select::Call(s)) => s.arguments.len(),
            RValue::MethodCall(s) | RValue::Select(crate::Select::MethodCall(s)) => s.arguments.len(),
            RValue::Closure(s) => s.upvalues.len(),
            _ => 0,
        };
        if width > 200_000usize.saturating_sub(self.nodes) { self.exhausted = true; return; }
        if FACTS >= FULL {
            if names_environment_function(value) {
                self.dynamic_environment = true;
            }
            match value {
                RValue::Local(local) => *self.calls.reads.entry(local.stable_id()).or_default() += 1,
                RValue::Call(call) | RValue::Select(crate::Select::Call(call)) => {
                    self.call(call, owner);
                    if debug_member(&call.value) == Some(Some(b"info".as_slice())) {
                        self.frames.info_calls += 1;
                        if reads_frame_identity(call) {
                            self.frames.read = true;
                        }
                        if reads_beyond_caller(call) {
                            self.frames.callers.extend(owner);
                        }
                        // The options come last: `debug.info(level, options)`,
                        // `debug.info(thread, level, options)`, `debug.info(f, options)`.
                        self.frames.functions |= !matches!(call.arguments.last(),
                            Some(RValue::Literal(Literal::String(options))) if !options.contains(&b'f'));
                    }
                }
                _ if is_debug_library(value) => self.frames.library += 1,
                RValue::Index(_) => match debug_member(value) {
                    Some(Some(name)) => {
                        self.frames.members += 1;
                        self.frames.info += u32::from(name == b"info");
                    }
                    Some(None) => self.frames.computed = true,
                    None => {}
                },
                _ => {}
            }
        }
        if !self.read_timing && let RValue::Literal(crate::Literal::String(bytes)) = value {
            self.literal_bytes = self.literal_bytes.saturating_add(bytes.len());
            if self.literal_bytes > 8 * 1024 * 1024 { self.exhausted = true; return; }
        }
        if let RValue::Closure(closure) = value {
            let identity = triomphe::Arc::as_ptr(&closure.function.0) as usize;
            if FACTS >= FULL {
                *self.calls.closures.entry(identity).or_default() += 1;
                self.created.entry(identity).or_insert((owner, self.statement_order, self.loops.len()));
            }
            if FACTS >= CAPTURES {
                let incoming = closure.upvalues.iter().map(|capture| {
                    let (Upvalue::Ref(local) | Upvalue::Copy(local)) = capture;
                    local.stable_id()
                }).collect::<FxHashSet<_>>();
                match self.upvalues.entry(identity) {
                    std::collections::hash_map::Entry::Vacant(entry) => { entry.insert(incoming); }
                    std::collections::hash_map::Entry::Occupied(mut entry) => {
                        if entry.get() != &incoming { self.ambiguous_upvalues.insert(identity); }
                        entry.get_mut().extend(incoming);
                    }
                }
            }
            for capture in &closure.upvalues {
                if !self.spend::<NODE_LIMIT>(depth) { return; }
                if FACTS >= CAPTURES {
                    let (Upvalue::Ref(local) | Upvalue::Copy(local)) = capture;
                    self.captured.insert(local.stable_id());
                    if let Upvalue::Ref(local) = capture { self.references.insert(local.stable_id()); }
                }
                if FACTS >= FULL {
                    let (Upvalue::Ref(local) | Upvalue::Copy(local)) = capture;
                    if matches!(capture, Upvalue::Copy(_)) {
                        self.copied_upvalues.entry(identity).or_default().insert(local.stable_id());
                    }
                    // A cell's closure may copy it into a nested one at any later time.
                    self.captured_at(local.stable_id(), owner);
                }
            }
            if self.visited.insert(identity) {
                // Only the full census reads a function's upvalues (writes to them).
                let upvalues = if FACTS >= FULL { self.upvalues[&identity].clone() } else { FxHashSet::default() };
                let (loops, statement_order) = (std::mem::take(&mut self.loops), self.statement_order);
                let function = closure.function.0.lock();
                if FACTS >= FULL {
                    for parameter in &function.parameters {
                        self.declare(parameter.stable_id(), Some(identity));
                    }
                }
                self.block::<FACTS, NODE_LIMIT>(&function.body.0, depth + 1, &upvalues, Some(identity));
                (self.loops, self.statement_order) = (loops, statement_order);
            }
        }
    }
}

/// The global `name`, or `_G.name` (`_G["name"]`).
fn names_global(value: &RValue, name: &[u8]) -> bool {
    match value {
        RValue::Global(global) => global.0 == name,
        RValue::Index(index) => matches!(index.left.as_ref(), RValue::Global(global) if global.0 == b"_G")
            && matches!(index.right.as_ref(), RValue::Literal(Literal::String(key)) if key == name),
        _ => false,
    }
}

/// `debug`, or `_G.debug`.
fn is_debug_library(value: &RValue) -> bool {
    names_global(value, b"debug")
}

/// For `debug.<name>`, `Some(Some(name))`; for a computed member of
/// `debug`, `Some(None)`; anything else `None`.
fn debug_member(value: &RValue) -> Option<Option<&[u8]>> {
    let RValue::Index(index) = value else { return None };
    if !is_debug_library(&index.left) {
        return None;
    }
    Some(match index.right.as_ref() {
        RValue::Literal(Literal::String(name)) => Some(name.as_slice()),
        _ => None,
    })
}

/// Whether `value` names getfenv or setfenv, as a global or as a key
/// (`_G.setfenv`), as Luau's compiler and the chunk's string table see it.
pub(crate) fn names_environment_function(value: &RValue) -> bool {
    matches!(value, RValue::Global(crate::Global(name)) | RValue::Literal(Literal::String(name))
        if matches!(name.as_slice(), b"getfenv" | b"setfenv"))
}

/// Whether a `debug.info` call reads which frames run. One frame more, a
/// helper's, changes no answer of `debug.info(1, "s"/"l")`: the running
/// function stays in this script (`s`), and no decompiled line keeps its
/// number anyway (`l`). A function (`f`), name (`n`) or arity (`a`), or a
/// caller (level 2 or deeper, which may be in another script), may name
/// another frame.
fn reads_frame_identity(call: &crate::Call) -> bool {
    !matches!(call.arguments.as_slice(), [
        RValue::Literal(Literal::Number(level)),
        RValue::Literal(Literal::String(options)),
    ] if *level == 1.0 && options.iter().all(|option| matches!(option, b's' | b'l')))
}

/// Whether a `debug.info` call in a function that code in a helper calls may
/// see the frame the helper adds, or one it shifts. The function's own frame
/// (level 1) stays; its caller (level 2) becomes the helper, in the same
/// script (`s`) and on no line the output keeps anyway (`l`). Its name (`n`),
/// identity (`f`) or arity (`a`), or a frame above (level 3 or deeper), may
/// change.
fn reads_beyond_caller(call: &crate::Call) -> bool {
    !matches!(call.arguments.as_slice(), [
        RValue::Literal(Literal::Number(level)),
        RValue::Literal(Literal::String(options)),
    ] if *level == 1.0 || (*level == 2.0 && options.iter().all(|option| matches!(option, b's' | b'l'))))
}

/// Whether `value` calls `debug.info` reading which frames run, or
/// `debug.traceback`, which lists them, closure bodies aside: a helper taking
/// a trace itself lists one more frame once its copies are calls. Unlike a
/// `debug.info` call, a trace taken elsewhere (in a function the code calls,
/// in an error handler, `xpcall(f, debug.traceback)`) marks nothing for the
/// module: it is the diagnostic of an error, like the position `error`
/// prefixes, and tracking its callers closed every Promise library, whose
/// error handler (an anonymous closure) takes one.
fn calls_debug_info(value: &RValue) -> bool {
    match value {
        RValue::Closure(_) => false,
        RValue::Call(call) | RValue::Select(crate::Select::Call(call))
            if (debug_member(&call.value) == Some(Some(b"info".as_slice())) && reads_frame_identity(call))
                || debug_member(&call.value) == Some(Some(b"traceback".as_slice())) =>
        {
            true
        }
        _ => !value.visit_rvalues(&mut |child| !calls_debug_info(child)),
    }
}

/// Whether `value` calls one of `names` (`f(...)`), closure bodies aside.
fn calls_any(value: &RValue, names: &FxHashSet<u64>) -> bool {
    match value {
        RValue::Closure(_) => return false,
        RValue::Call(call) | RValue::Select(crate::Select::Call(call))
            if matches!(call.value.as_ref(), RValue::Local(callee) if names.contains(&callee.stable_id())) =>
        {
            return true;
        }
        _ => {}
    }
    !value.visit_rvalues(&mut |child| !calls_any(child, names))
}

/// The root global of an import path (up to three names) and its field count.
fn import_root(value: &RValue) -> Option<(&[u8], usize)> {
    fn root(value: &RValue, depth: usize) -> Option<(&[u8], usize)> {
        match value {
            RValue::Global(global) => Some((&global.0, depth)),
            RValue::Index(index) if depth < 2 && matches!(*index.right, RValue::Literal(Literal::String(_))) => {
                root(&index.left, depth + 1)
            }
            _ => None,
        }
    }
    root(value, 0)
}

/// Classify builtin/library names (`print`, `math.max`, `Enum.KeyCode.E`);
/// an external environment can still make their lookup observable.
/// A builtin global or a member of a fixed library table (`print`,
/// `math.max`): GETIMPORT reads it without raising. A member's own field
/// may not exist (`math.abs.missing` indexes a function), and `Enum`
/// raises for a name it lacks (`Enum.KeyCode.E` included).
fn import_cannot_raise(value: &RValue) -> bool {
    import_root(value).is_some_and(|(name, fields)| match fields {
        0 => builtin_global(name),
        1 => fixed_library(name) && name != b"Enum",
        _ => false,
    })
}

pub fn library_import(value: &RValue) -> bool {
    import_root(value).is_some_and(|(name, fields)| if fields == 0 { builtin_global(name) } else { fixed_library(name) })
}

/// What a chunk's bytecode shows about its globals, for passes that run
/// before an AST census ([`CaptureSafety`]) exists. The default knows of no
/// assignment and no environment change.
#[derive(Clone, Debug, Default)]
pub struct ChunkGlobals {
    /// The chunk names `getfenv` or `setfenv`: a function may get globals of
    /// its own, any of which may be a table with an `__index`.
    pub dynamic_environment: bool,
    /// Globals the chunk assigns (SETGLOBAL): `math = setmetatable(...)`.
    pub written: FxHashSet<Vec<u8>>,
    /// Some global the chunk reads or assigns has a name no identifier
    /// spells (patched bytecode only): source reaches it as
    /// `getfenv(1)["name"]`.
    pub unspellable: bool,
}

impl ChunkGlobals {
    /// A library name with no recorded environment/root write in this chunk;
    /// this does not prove lookup purity or exclude replacement by outside code.
    pub fn fixed_library_import(&self, value: &RValue) -> bool {
        !self.dynamic_environment
            && library_import(value)
            && import_root(value).is_some_and(|(name, _)| !self.written.contains(name))
    }
}

/// Names of globals Luau and Roblox provide.
fn builtin_global(name: &[u8]) -> bool {
    fixed_library(name)
        || matches!(
            name,
            b"assert" | b"error" | b"getmetatable" | b"setmetatable" | b"ipairs" | b"pairs" | b"next"
                | b"pcall" | b"xpcall" | b"print" | b"rawequal" | b"rawget" | b"rawset" | b"rawlen"
                | b"select" | b"tonumber" | b"tostring" | b"type" | b"typeof" | b"unpack" | b"require"
                | b"newproxy" | b"gcinfo" | b"game" | b"workspace" | b"Workspace" | b"script" | b"plugin"
                | b"shared" | b"_G" | b"tick" | b"time" | b"wait" | b"spawn" | b"delay" | b"warn"
                | b"elapsedTime" | b"settings" | b"UserSettings"
        )
}

/// Names commonly used for library tables.
fn fixed_library(name: &[u8]) -> bool {
    matches!(
        name,
        b"math" | b"string" | b"table" | b"bit32" | b"utf8" | b"os" | b"coroutine" | b"buffer" | b"vector"
            | b"debug" | b"task" | b"Enum" | b"Instance" | b"Vector3" | b"Vector2" | b"Vector3int16"
            | b"Vector2int16" | b"CFrame" | b"Color3" | b"ColorSequence" | b"ColorSequenceKeypoint"
            | b"NumberSequence" | b"NumberSequenceKeypoint" | b"NumberRange" | b"UDim" | b"UDim2" | b"Rect"
            | b"Ray" | b"Region3" | b"Region3int16" | b"BrickColor" | b"TweenInfo" | b"Random" | b"DateTime"
            | b"PhysicalProperties" | b"Font" | b"Faces" | b"Axes" | b"PathWaypoint" | b"RaycastParams"
            | b"OverlapParams" | b"SharedTable" | b"Content"
    )
}

/// Deterministic work fuel bounds candidate comparisons independently of host
/// speed/thread scheduling. Never commit a match if its ambiguity scan runs out.
pub(crate) struct SearchBudget {
    remaining: std::cell::Cell<usize>,
    exhausted: std::cell::Cell<bool>,
}
/// Node units one module's de-inline search may spend. The largest real
/// module (GardenVisualRegistry, 2,300 lines, 60 helpers) spends about 23M
/// with the value-site result modes and discard variants; past the budget
/// every remaining site is refused, so it bounds pathological inputs only.
const SEARCH_BUDGET: usize = 32_000_000;

impl Default for SearchBudget {
    fn default() -> Self {
        Self { remaining: std::cell::Cell::new(SEARCH_BUDGET), exhausted: std::cell::Cell::new(false) }
    }
}
impl SearchBudget {
    pub(crate) fn spend(&self, nodes: usize) -> bool {
        if self.exhausted.get() { return false; }
        let Some(left) = self.remaining.get().checked_sub(nodes.max(1)) else {
            self.exhausted.set(true);
            crate::telemetry::count("deinline_search_budget_refused", 1);
            return false;
        };
        self.remaining.set(left);
        true
    }
    pub(crate) fn exhausted(&self) -> bool { self.exhausted.get() }
}

