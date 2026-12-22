//! De-inliner: reverses Luau `-O2` function inlining.
//!
//! The Roblox Luau compiler at `-O2` inlines small local functions: it copies
//! the callee's body into each caller's bytecode at the call site. medal
//! faithfully reproduces that, so the output shows the function inlined
//! everywhere instead of called. This pass detects those inlined regions and
//! rewrites them back into real calls `funcName(args)`. Each rebuilt call
//! carries its `rebuilt` attribute; the formatter prints the site comment and
//! the definition's count from it, so no marker statement enters the tree.
//!
//! Correctness is paramount: the pass is verification-gated. It only converts a
//! region when it can structurally *prove* the region is a context-specialised
//! copy of a recovered function body (under a substitution that yields the
//! arguments). Anything unproven is left exactly as-is. See the per-function /
//! per-site refusal gates below — when in doubt, REFUSE.
//!
//! Approach: canonicalise the early-return ⇄ guard duality that inlining
//! introduces (the inverse of `flatten_guards`), then structurally unify the
//! recovered body against a candidate statement-region — treating the function's
//! parameters and own locals as binding-holes and requiring everything else
//! (upvalues by pointer identity, globals, method/field names, literals,
//! operators, node kinds) to match exactly.

mod constant_copies;
mod local_queries;
pub mod evidence;
pub(crate) mod fold;
mod statement_values;
pub(crate) use statement_values::{visit_stmt_rvalues, visit_stmt_rvalues_mut};

use parking_lot::Mutex;
use rustc_hash::{FxHashMap, FxHashSet};
use triomphe::Arc;

use crate::{
    Assign, Binary, BinaryOperation, Block, Call, Closure, Function, GenericFor, If,
    LValue, Literal, LocalRw, MethodCall, NumericFor, RValue, RcLocal, Reduce, Repeat, Return,
    Select, SideEffects, Statement, Table, Traverse, Unary, UnaryOperation, Upvalue, While,
};

type FnPtr = *const Mutex<Function>;

// ---- TEMPORARY PROFILING (env-gated, remove before ship) ----
#[doc(hidden)]
pub mod dprof {
    use std::sync::atomic::{AtomicU64, Ordering};
    pub static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    #[inline(always)]
    pub fn on() -> bool {
        *ON.get_or_init(|| std::env::var("MEDAL_PROF").is_ok())
    }
    #[inline(always)]
    pub fn inc(c: &AtomicU64, n: u64) {
        if on() {
            c.fetch_add(n, Ordering::Relaxed);
        }
    }
    pub static COLLECT_TARGETS_US: AtomicU64 = AtomicU64::new(0);
    pub static CANON_TOP_LEN_CALLS: AtomicU64 = AtomicU64::new(0);
    pub static CANON_TOP_LEN_US: AtomicU64 = AtomicU64::new(0);
    pub static CANON_RECURSE_CALLS: AtomicU64 = AtomicU64::new(0);
    pub static CANON_RECURSE_US: AtomicU64 = AtomicU64::new(0);
    pub static UNIFY_CALLS: AtomicU64 = AtomicU64::new(0);
    pub static UNIFY_US: AtomicU64 = AtomicU64::new(0);
    pub static MATCH_CALLS: AtomicU64 = AtomicU64::new(0);
    pub static MATCH_US: AtomicU64 = AtomicU64::new(0);
    pub static WIDTH_ITERS: AtomicU64 = AtomicU64::new(0);
    pub static COLLAPSE_US: AtomicU64 = AtomicU64::new(0);
    pub static ITERATIONS: AtomicU64 = AtomicU64::new(0);
    pub static BHR_CALLS: AtomicU64 = AtomicU64::new(0);
    pub static BHR_US: AtomicU64 = AtomicU64::new(0);

    pub fn dump() {
        if std::env::var("MEDAL_PROF").is_err() {
            return;
        }
        eprintln!("---- DEINLINE PROF (times in ns) ----");
        for (n, v) in [
            ("iterations", &ITERATIONS),
            ("collect_targets_us", &COLLECT_TARGETS_US),
            ("match_calls", &MATCH_CALLS),
            ("match_us", &MATCH_US),
            ("width_iters", &WIDTH_ITERS),
            ("canon_top_len_calls", &CANON_TOP_LEN_CALLS),
            ("canon_top_len_us", &CANON_TOP_LEN_US),
            ("canon_recurse_calls", &CANON_RECURSE_CALLS),
            ("canon_recurse_us", &CANON_RECURSE_US),
            ("unify_calls", &UNIFY_CALLS),
            ("unify_us", &UNIFY_US),
            ("block_has_return_calls", &BHR_CALLS),
            ("block_has_return_us", &BHR_US),
            ("collapse_us", &COLLAPSE_US),

        ] {
            eprintln!("{:<24} {:>12}", n, v.load(Ordering::Relaxed));
        }
    }
    pub struct T(Option<std::time::Instant>, &'static AtomicU64);
    impl T {
        #[inline(always)]
        pub fn new(c: &'static AtomicU64) -> Self {
            T(on().then(std::time::Instant::now), c)
        }
    }
    impl Drop for T {
        fn drop(&mut self) {
            if let Some(s) = self.0 {
                self.1
                    .fetch_add(s.elapsed().as_nanos() as u64, Ordering::Relaxed);
            }
        }
    }
}
// ---- END TEMPORARY PROFILING ----

/// De-inline rejection reason (P11-C telemetry). Recorded by `deinline_reject!`
/// at each `collect_targets` gate so a corpus run can report WHICH gate refuses
/// each candidate (directing where remaining recall actually is) instead of
/// guessing. Defined unconditionally (it is tiny + `dead_code` without the
/// feature) so call sites compile in both modes.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy)]
enum RejectReason {
    /// Binder written more than once (reassigned) — not a stable call target.
    TargetStillReferenced,
    /// Variadic helper — `...`→multi-arg arity unprovable (P5-B).
    Variadic,
    /// Body contains a closure / goto / label / close / comment / lifter for-node.
    UnsafeBody,
    /// Return shape refused: multi-value, mixed void/value, bare-vararg leaf, or a
    /// non-terminal value return (`classify_returns` / `value_leaf_shape`).
    UnsupportedReturnShape,
    /// Canon collapsed the body to nothing.
    EmptyPattern,
    /// Below the `anchors >= 2` readability floor (P3, kept refused).
    LowAnchorScore,
    /// Capture shape cannot be proven within the deterministic target budget.
    ShapeBudget,
}

impl RejectReason {
    /// The reason's name in `--stats-json`.
    fn name(self) -> &'static str {
        self.counter().trim_start_matches("reject_")
    }

    fn counter(self) -> &'static str {
        match self {
            Self::TargetStillReferenced => "reject_reassigned_binder",
            Self::Variadic => "reject_variadic",
            Self::UnsafeBody => "reject_unsafe_body",
            Self::UnsupportedReturnShape => "reject_return_shape",
            Self::EmptyPattern => "reject_empty_pattern",
            Self::LowAnchorScore => "reject_low_anchors",
            Self::ShapeBudget => "reject_shape_budget",
        }
    }
}

/// Trace a de-inline target rejection of the helper bound to `$binder`. With
/// the `deinline_trace` feature it prints the gate + function name to stderr.
/// Optional JSON profiling records only a static reason counter, and
/// `--stats-json` the reason per helper; neither evaluates the function-name
/// argument.
macro_rules! deinline_reject {
    ($reason:expr, $binder:expr, $name:expr) => {{
        if crate::telemetry::enabled() { crate::telemetry::count($reason.counter(), 1); }
        crate::reconstruction_stats::refuse_helper($binder.stable_id(), $reason.name());
        #[cfg(feature = "deinline_trace")]
        {
            let _r: RejectReason = $reason;
            eprintln!("DEINLINE_REJECT\treason={:?}\tfn={}", _r, $name);
        }
    }};
}

#[derive(PartialEq, Clone, Copy)]
enum TKind {
    /// Void: every leaf falls through / returns no value. Inlined as a plain
    /// statement region; emitted as `f(args)`.
    Void,
    /// Value: every leaf returns exactly one SCALAR value. Inlined as
    /// `local RESULT; ...; RESULT = X`; emitted as `local RESULT = f(args)`.
    Value,
}

/// Where a Value target's init-less RESULT-register declaration sits at the call
/// site, relative to the start of the inlined body.
#[derive(PartialEq, Clone, Copy)]
enum ValueAnchor {
    /// The RESULT decl is the FIRST statement of the inlined region (the callee
    /// body has no leading non-branch statement). Matched by `match_value`. This
    /// is the only shape pre-§8, so it is byte-for-byte the original behaviour.
    AtResultDecl,
    /// The callee body has K leading non-branch statements (its own locals,
    /// computed before the value is produced). At the call site those K statements
    /// precede the interposed `local RESULT` decl: `<prefix…> ; local RESULT ;
    /// <value branch>`. Matched by `match_value_prefixed` (proposal §8). Scoped to
    /// K==1 (`prefix_len == 1`).
    AtPrefix,
}

struct Target {
    f_local: RcLocal,
    func_ptr: FnPtr,
    kind: TKind,
    pat: Vec<Statement>, // canon(body); for Value targets the leaves are `return X`
    pat_raw_len: usize,  // raw body length (Value window ceiling)
    /// Void window ceiling: `tail_spine_len(body)` (see there) — the raw body
    /// length plus the arms of every tail-spine `if` that inlining may lift into
    /// guard form at the site.
    pat_spine_len: usize,
    /// Node count of `pat`: the most one unification against it can walk.
    pat_nodes: usize,
    /// Tried at every position in this fixed-point iteration. After the first
    /// iteration only a target that can match anew is: its own body was
    /// rewritten, its pattern calls a helper that gained call sites, a site it
    /// matched was refused as ambiguous, or it compares against the rest of the
    /// block (`cps_loop_return`).
    focused: bool,
    /// For Value targets: where the RESULT-register decl sits (see `ValueAnchor`).
    /// `Void` targets always use `AtResultDecl` (unused for them).
    value_anchor: ValueAnchor,
    /// For `AtPrefix` Value targets: the number of leading callee-prefix pattern
    /// statements before the value-producing branch (the pattern's last
    /// statement). 0 for every other target. Scoped to 1 in the first cut.
    prefix_len: usize,
    /// Discriminant of `pat[0]` — the variant of the pattern's first statement.
    /// Cheap O(1) prefilter: `canon` drops leading `Empty`s and preserves the
    /// first surviving statement's variant (an unguarded `if` stays an `if`), so
    /// a Void pattern can only match at a position whose first non-`Empty`
    /// statement shares this variant. Void patterns never contain a `Return`
    /// (`block_has_return`-gated), so the variant is unambiguous for them.
    pat0_kind: std::mem::Discriminant<Statement>,
    /// Hash of `pat[0]`'s fixed-name anchor (method / global-call name), or `None`
    /// when it has none — a second O(1) prefilter dimension alongside `pat0_kind`,
    /// sound by `stmt_anchor_key`'s contract. Cuts per-position work when many
    /// same-variant targets differ only by name.
    pat0_anchor_key: Option<u64>,
    params: FxHashSet<RcLocal>, // P
    locals: FxHashSet<RcLocal>, // L (declared callee-locals)
    param_order: Vec<RcLocal>,
    /// Parameters the callee body WRITES (`p = p + 1`, …), in parameter order. The
    /// inliner cannot write through the caller's argument, so at every inlined site
    /// it materialises such a param as a fresh local initialised with the argument
    /// — `local L = ARG` immediately before the inlined body, which then writes `L`.
    /// These are therefore matched as callee LOCALS (they sit in `locals`, not
    /// `params`); [`absorb_arguments`] takes that declaration into the call,
    /// recovering `ARG` as the argument, or, where SSA coalesced `L` into a
    /// dead caller local, passes that local.
    written_params: Vec<RcLocal>,
    /// Parameters the callee body NEVER reads (F6a). On a non-variadic helper an
    /// unread param cannot be observed, so a call-site region that matches the body
    /// minus that param is still a valid de-inline: `try_unify_site` supplies `nil`
    /// for it (trailing such args are trimmed). Computed once via `collect_reads`
    /// over the body, nested blocks and closure bodies included. Empty for the
    /// overwhelmingly common all-params-read helper, so this changes nothing for
    /// those.
    unread: FxHashSet<RcLocal>,
    /// The parameters the body reads once, before anything observable, in
    /// the order it reads them ([`crate::evaluation_order::LeadingReads`]).
    /// Luau evaluated the arguments in parameter order right before the
    /// inlined body, so arguments that run code may still move back into the
    /// call when they are such reads, in that order
    /// (`tween(TweenInfo.new(...), { ... })`). Read off the pattern the
    /// first time a site needs it ([`Target::leading`]).
    leading: std::cell::OnceCell<crate::evaluation_order::LeadingReads>,
    /// Outer locals the body reads that a closure assigns. The helper
    /// fetches one as an upvalue where it stands; a site holding it in a
    /// register reads it when an operation runs, maybe after a call changed
    /// it (`x + change()`), so such a site is refused
    /// ([`crate::evaluation_order::region_late_read_conflict`]). Read off
    /// the pattern the first time a site needs it ([`Target::free_cells`]).
    free_cells: std::cell::OnceCell<Vec<RcLocal>>,
    /// A parameter-dependent branch or eligible leading concat snapshot can
    /// change statement shape after constant argument propagation. This is the
    /// cold precomputed gate for the Tier-B partial-evaluation fallback.
    specializable: bool,
    /// The fewest top-level statements a specialized copy keeps: the
    /// pattern's, less those only its declarations from parameters let
    /// constants fold away ([`foldable_statements`]); none where a branch,
    /// a concat or a truth reads a parameter itself.
    specialized_floor: usize,
    /// Parameters read where only their truth matters
    /// ([`truth_tested_params`]), in parameter order. Luau folds such a read
    /// of a constant argument away, so a copy may keep no trace of it; Tier B
    /// then tries `true` and `false` for it.
    truth_params: Vec<RcLocal>,
    /// The [`Target::truth_params`] whose value is read too (`parent or
    /// root`, `if timeout then x.Value = timeout end`): an optional argument,
    /// left out rather than `false` where the copy says it was false.
    optional_params: Vec<RcLocal>,
    /// [`try_truth`]'s specializations of `pat`, built on first use: `None`
    /// where too little of the body is left.
    specializations: std::cell::RefCell<FxHashMap<(usize, InferredTruth), Option<std::rc::Rc<Vec<Statement>>>>>,
    /// A Value target with a path that falls off the end of the body instead
    /// of returning one value (`if c then return x end`). Exact only where the
    /// result is one nil-initialized local (`local r; if c then r = x end`):
    /// a call that falls off returns nothing, which `r` reads as nil.
    falls_off: bool,
    /// The pattern retains a void `return` inside a loop.  Such a return is
    /// lowered by inlining into a loop guard plus a cloned caller continuation;
    /// the CPS matcher verifies that continuation before refolding it.
    cps_loop_return: bool,
    /// A Value target returning from inside a loop ([`loop_return_split`]):
    /// the index in `pat` of that loop, which is also the number of the
    /// helper's statements before it. Its sites store the value and leave
    /// through a flag and a `break` ([`match_value_loop`]). `None` for every
    /// other target.
    loop_exit_at: Option<usize>,
    /// The helper's own locals that its body ends by returning
    /// ([`local_tuple_return`]). Its pattern is the body before that return,
    /// matched as a void region whose site declares the caller's locals in
    /// their place; rebuilt as `local set, key = f(args)`. Empty for every
    /// other target.
    returns: Vec<RcLocal>,
    /// The unwritten parameters a value leaf returns as they are (`return
    /// source`), in parameter order. Where the caller stores the result into
    /// that very argument (`buf = expand(buf, n)`), Luau's copy has nothing
    /// on the leaf's path: it would store a register into itself. Such a
    /// leaf matches an empty block only with its parameter pre-bound to the
    /// result local ([`Bindings::elide`], [`match_assigned_value`]).
    identity_params: Vec<RcLocal>,
    /// This void target is a value helper's body as a call for no result
    /// runs it ([`discard_body`]). Its guards keep the value helper's
    /// polarity ([`unify_stmt`]'s flip).
    discarded: bool,
    /// [`match_assigned_value`] is tried in this fixed-point iteration (see
    /// `deinline`'s assign phase).
    assigns: bool,
    /// For a discard target: the parameter every leaf of the value helper
    /// returns, if one. Its call hands back that argument, so a site keeping
    /// the argument's temp alive declares the result from the call
    /// (`local t = track(task.delay(1, f))`).
    returns_parameter: Option<RcLocal>,
    /// Every call of the helper returns exactly one value (Luau's
    /// `returnsOne`, read off its declaration before any rewrite): its call
    /// may stand where all of a value's results are taken (`return f(x)`).
    single_valued: bool,
    /// The value `V` of a value helper whose whole body is `return V`, when
    /// its copies may be rebuilt wherever the caller evaluates them
    /// ([`match_hosted_value`]).
    hosted: Option<RValue>,
    /// For a discard target: the outer local every leaf of the value helper
    /// returns (`return ignoreList`). Its copy leaves the value there, which
    /// the statement after it may read first ([`host_returned_cell`]).
    returns_cell: Option<RcLocal>,
    /// A specialization variant ([`specialization_variants`]): the truth
    /// parameter its pattern was specialized for, and the constant its
    /// calls pass there.
    inferred: Option<(RcLocal, InferredTruth)>,
    /// The helper's own locals declared once as a function literal that
    /// DUPCLOSURE shares, and only ever called, there and in its own body
    /// (`local function DeepCopy(t) ... DeepCopy(v) ... end; return
    /// DeepCopy(t)`): no code can see whether the helper's object or the
    /// copy's runs, so such a literal may match ([`unify_closure`]). The
    /// site's local is the region's own, dead after it, and unifies with
    /// these reads one for one. Read through [`Target::private_closure`].
    private_closures: FxHashSet<RcLocal>,
    /// An orphan's target ([`Orphan`]): the function whose body its
    /// kept-aside declaration belongs to (`None`: the chunk). Active in all
    /// of that body; its declaration goes back in once a call is rebuilt.
    orphan: Option<Option<FnPtr>>,
    /// The helper's body as it was before a rewrite in it (dual-version
    /// patterns, [`HelperCache::earlier`]): its copies at sites may still
    /// hold the code a call of another helper now stands for there.
    earlier_body: bool,
    /// The helper's bytecode prototype, which line evidence names.
    proto: Option<usize>,
    /// Below the readability floor (`anchor_score`): the helper is matched
    /// only where line info shows its copies, all of them or none, in each
    /// function ([`Evidence`], the evidence rounds of [`deinline`]).
    evidence: bool,
    /// An evidence target standing for a value helper's copies evaluated in
    /// place ([`match_hosted_value`]) that only the size floors refuse: a
    /// value smaller than the expression helpers' floor, or a call saving
    /// less. It tries no other site shape.
    hosted_only: bool,
    /// A fold variant ([`fold_variant`]): the module's pure helpers, which
    /// its constant-fold equations may fold through. Its matches stand for
    /// copies whose constant arguments Luau folded (`fade(part, 0.5)`).
    fold: Option<std::rc::Rc<fold::PureHelpers>>,
    /// For a fold variant: the values the helper returns whole, which no
    /// equation may stand for (a copy folded whole is the constant
    /// ledger's, [`constant_copies`]).
    fold_roots: Vec<RValue>,
    /// What line info says of the module's inlined copies, when it has
    /// line info.
    lines: Option<std::rc::Rc<Evidence>>,
    /// The source lines of the helper's own code ([`written_elsewhere`]).
    own_lines: crate::source_lines::SourceLines,
    /// For a select's twin ([`select_return`]): the parameters its `c and p
    /// or q` needs truthy, which a copy's arguments must be.
    select_truthy: Vec<RcLocal>,
    /// For a fold variant: its pattern has a select a constant truth decides
    /// ([`parameter_select`]), whose copies load no constant.
    folds_truth: bool,
    captures: std::rc::Rc<crate::deinline_safety::CaptureSafety>,
    search: std::rc::Rc<crate::deinline_safety::SearchBudget>,
    /// `canon(&self.pat)`, built on first use: every caller mutates its
    /// copy (specialization, folds), so each one gets a clone.
    canon_pat: std::cell::OnceCell<Vec<Statement>>,
    /// [`try_site_constant`]'s `tested`: the truth parameters the pattern
    /// tests by type, in parameter order. `None` (empty) for most helpers.
    tested_params: std::cell::OnceCell<Vec<RcLocal>>,
    /// [`try_site_constant`]'s `own`: every literal the pattern holds.
    own_literals: std::cell::OnceCell<Vec<Literal>>,
}

/// What line info says of the inlined copies in one de-inline run (plan
/// E1, [`evidence`]): the copies of each helper in each function, and each
/// function body's prototype, read where the scan enters the body (it is
/// locked then). Evidence only admits a helper below the floor in a
/// function, or refuses a match; unification proves every rewrite.
pub(crate) struct Evidence {
    copies: std::rc::Rc<evidence::Copies>,
    protos: std::cell::RefCell<FxHashMap<FnPtr, Option<usize>>>,
}

impl Evidence {
    /// The prototype of `function` (`None`: the chunk's main one), once the
    /// scan entered it.
    fn caller(&self, function: Option<FnPtr>) -> Option<usize> {
        match function {
            None => Some(self.copies.main),
            Some(function) => self.protos.borrow().get(&function).copied().flatten(),
        }
    }

    /// The copies of the helper of prototype `helper` in `function`'s code.
    fn copies(&self, function: Option<FnPtr>, helper: Option<usize>) -> u32 {
        match (self.caller(function), helper) {
            (Some(caller), Some(helper)) => self.copies.copies(Some(caller), helper),
            _ => 0,
        }
    }

    /// The copies of the helper of prototype `helper` inside copies of other
    /// helpers in `function`'s code.
    fn nested_copies(&self, function: Option<FnPtr>, helper: Option<usize>) -> u32 {
        match (self.caller(function), helper) {
            (Some(caller), Some(helper)) => self.copies.nested_copies.get(&(caller as u32, helper as u32)).copied().unwrap_or(0),
            _ => 0,
        }
    }

    /// [`Self::copies`] with [`Self::nested_copies`], which an evidence
    /// round also counts ([`evidence::counts_agree`]).
    fn copies_at_any_depth(&self, function: Option<FnPtr>, helper: Option<usize>) -> u32 {
        self.copies(function, helper) + self.nested_copies(function, helper)
    }

    /// Honesty refusal, part (b): line info shows none of `helper`'s code
    /// in `function`, at any depth of copies, so a match there is code of
    /// something else (`table.clone(tbl)` in `DeepCopy`'s body is no copy of
    /// `Copy(t, false)`). Unknown prototypes say nothing.
    fn absent(&self, function: Option<FnPtr>, helper: Option<usize>) -> bool {
        match (self.caller(function), helper) {
            (Some(caller), Some(helper)) => !self.copies.present(Some(caller), helper),
            _ => false,
        }
    }
}

#[derive(Default, Clone)]
pub(crate) struct Bindings {
    pub(crate) params: FxHashMap<RcLocal, RValue>,
    locals: FxHashMap<RcLocal, RcLocal>,
    locals_rev: FxHashMap<RcLocal, RcLocal>,
    /// For Value targets: the single caller local that every `return X` in the
    /// pattern maps to (i.e. the inlined result local `RESULT`).
    result: Option<RcLocal>,
    /// The identity parameter pre-bound to `result` ([`match_assigned_value`]):
    /// a pattern block that only returns it stands for an empty site block,
    /// on whose path the result keeps the argument it already holds.
    elide: Option<RcLocal>,
    /// `result` is a local the caller already has, stored into by the leaves
    /// (`R = f(args)`), rather than one the site declares.
    assigned: bool,
    /// The site returns the helper's value itself: each `return X` of the
    /// pattern stands for a `return X` of the site ([`match_returned_value`]).
    returning: bool,
    /// The site's loop exits were given back as returns ([`exit_result_loops`]).
    loop_exits: bool,
    /// `result` is a local the site declared without a value and that only
    /// the leaves store into: a pattern block that only returns `nil`
    /// stands for an empty site block, on whose path the result keeps that
    /// `nil` (nil-leaf elision, [`match_value`]).
    elide_nil: bool,
    /// Constant-fold equations ([`MatchCtx::fold`]): a value of the
    /// pattern computed from parameters, and the literal of the site it
    /// must fold to.
    pub(crate) equations: Vec<(RValue, Literal)>,
    /// A select a constant truth decided ([`parameter_select`]): a fold the
    /// base target does not stand for, as an equation.
    truth_folded: bool,
    /// Parameters an aligned seeding gave a constant for its truth alone
    /// ([`seed_aligned`]), in that order: the call stands for them as an
    /// inferred match does.
    truths: Vec<RcLocal>,
    /// Those of them given `nil`: left out of the call when last, as a call
    /// leaves out an argument.
    left_out: Vec<RcLocal>,
}

impl Bindings {
    pub(crate) fn local_binding(&self, pattern: &RcLocal) -> Option<&RcLocal> {
        self.locals.get(pattern)
    }
}

/// The only target context the *expression*-level unifier (`unify_rvalue` and the
/// `unify_*` helpers it calls) actually reads: the binding-hole sets. `params` are
/// bind-once holes (each binds to one caller argument expression, and every later
/// occurrence must match it); `locals` are the callee's own declared locals,
/// matched as an injective renaming. Everything else (globals, literals, operators,
/// upvalues by `RcLocal` identity, ...) must match exactly.
///
/// Factoring this out of `Target` lets the §7 expression de-inliner
/// (`crate::expr_deinline`) reuse the exact same battle-tested structural unifier
/// (bit-exact literals, closure-arg refusal, param consistency, local injectivity)
/// without depending on the statement-only `Target` fields (`pat`, `kind`,
/// `value_anchor`, ...). The statement matcher builds one via [`Target::ctx`].
pub(crate) struct MatchCtx<'a> {
    pub(crate) params: &'a FxHashSet<RcLocal>,
    pub(crate) locals: &'a FxHashSet<RcLocal>,
    /// The module's census, when the matcher has one: it tells the outer
    /// locals no code assigns after their declaration ([`unify_closure`]).
    pub(crate) captures: Option<&'a crate::deinline_safety::CaptureSafety>,
    /// Constant-fold equations (plan E2): where a value of the pattern
    /// computed from parameters meets a literal of the site, the match
    /// records the equation ([`Bindings::equations`]) instead of failing,
    /// for its target to prove ([`resolve_equations`]), with the pure
    /// helpers its calls may fold through. `None`: a literal matches only
    /// the same literal.
    pub(crate) fold: Option<&'a fold::PureHelpers>,
}

impl Target {
    /// Whether `binder` holds a shared literal no code but calls sees
    /// ([`Target::private_closures`]). The pattern of a helper returning
    /// several values ends in its results, not in the `return` reading them
    /// ([`Target::returns`]): a result reaches the caller, whose code may
    /// compare it (`local a, b = pair(); print(a == b)`), and the helper's
    /// object is not its inlined copy's.
    fn private_closure(&self, binder: &RcLocal) -> bool {
        self.private_closures.contains(binder) && !self.returns.contains(binder)
    }

    fn ctx(&self) -> MatchCtx<'_> {
        MatchCtx {
            params: &self.params,
            locals: &self.locals,
            captures: Some(&self.captures),
            fold: self.fold.as_deref(),
        }
    }

    /// [`Target::canon_pat`]: the pattern's canonical copy, built once.
    fn canon_pat(&self) -> Vec<Statement> {
        self.canon_pat.get_or_init(|| canon(&self.pat)).clone()
    }

    /// [`Target::leading`]: the parameters whose arguments may run code
    /// before the body, read once, before anything observable, in order.
    /// The body's own locals are its registers; an outer local is its
    /// upvalue, fetched where it stands.
    fn leading(&self) -> &crate::evaluation_order::LeadingReads {
        self.leading.get_or_init(|| self.leading_reads_of(&self.pat))
    }

    /// [`Self::leading`] of `pat`, the body or a specialization of it.
    fn leading_reads_of(&self, pat: &[Statement]) -> crate::evaluation_order::LeadingReads {
        let facts = crate::evaluation_order::Body {
            registers: &|local| self.params.contains(local) || self.locals.contains(local),
            unchanged: &|value| self.captures.unchanged_by_calls(value),
        };
        let unwritten: Vec<RcLocal> = self.param_order.iter().filter(|p| self.params.contains(*p)).cloned().collect();
        crate::evaluation_order::LeadingReads::new(pat, &unwritten, |p| count_local_reads(pat, p) == 1, &facts)
    }

    /// How many leading parameters reach the last one the body reads: a
    /// call passing fewer leaves read parameters out ([`fill_left_out`]).
    fn read_arity(&self) -> usize {
        self.param_order.iter().rposition(|param| !self.unread.contains(param)).map_or(0, |at| at + 1)
    }

    /// Whether `param` is the last parameter the body reads: a call may
    /// leave its argument out, and every one after it.
    fn trailing(&self, param: &RcLocal) -> bool {
        self.param_order
            .iter()
            .position(|other| other == param)
            .is_some_and(|at| self.param_order[at + 1..].iter().all(|later| self.unread.contains(later)))
    }

    /// A specialization variant ([`Target::inferred`]) is tried only once
    /// the other targets are stable, with the assignment phase: a copy for
    /// a non-constant argument (`f(x, p >= 50)`, an `if` around both
    /// specialized bodies) holds a variant's copy in each arm, and the
    /// whole copy must be rebuilt before its arms are.
    fn late(&self) -> bool {
        self.inferred.is_some()
    }

    /// [`Target::free_cells`].
    fn free_cells(&self) -> &[RcLocal] {
        self.free_cells.get_or_init(|| {
            let mut pat_reads: FxHashSet<RcLocal> = FxHashSet::default();
            collect_reads(&self.pat, &mut pat_reads);
            let mut free_cells: Vec<RcLocal> = pat_reads
                .into_iter()
                .filter(|l| !self.params.contains(l) && !self.locals.contains(l) && self.captures.closure_written(l))
                .collect();
            free_cells.sort();
            free_cells
        })
    }
}

// ===================================================================
// Entry point
// ===================================================================

/// What one fixed-point iteration rewrote: the helpers it spliced calls to,
/// and the function bodies it spliced into (`None` is the chunk). `contested`
/// holds the helpers of every site refused because two of them matched: a
/// rival whose pattern changes may leave the other one unambiguous.
#[derive(Default)]
struct Progress {
    binders: FxHashSet<RcLocal>,
    bodies: FxHashSet<Option<FnPtr>>,
    contested: FxHashSet<RcLocal>,
    /// The bodies the previous iteration rewrote. A rewrite at a site can
    /// make another helper match there (`local r = choose(c)` then gives
    /// `overwrite` the copy it starts with), so every active target is tried
    /// anew in these bodies, focused or not.
    revisit: FxHashSet<Option<FnPtr>>,
    /// Each body's priority key per target
    /// ([`crate::reconstruction_search::priority_keys`]), read once per
    /// iteration however many blocks it has.
    priorities: FxHashMap<Option<FnPtr>, Option<std::rc::Rc<Vec<bool>>>>,
    /// Where a target's own matcher found a site, by block, position and
    /// target ([`Rescan`]).
    found: FxHashSet<(usize, usize, usize)>,
    /// What the previous scan tried, when this one starts on the same tree.
    rescan: Option<Rescan>,
    /// The sites rewritten so far.
    splices: usize,
    /// The orphans' targets active in each function body ([`Orphan`]),
    /// by the body (`None`: the chunk).
    orphan_scopes: FxHashMap<Option<FnPtr>, Vec<usize>>,
    /// Each orphan's twin class ([`Orphan::twin`]), by its binder.
    orphan_twins: std::rc::Rc<FxHashMap<RcLocal, usize>>,
    /// The evidence round this iteration is ([`EvidenceRound`]).
    evidence: EvidenceRound,
    /// The evidence rounds count copies inside copies of other helpers too,
    /// for these pairs of a function's prototype and a helper
    /// ([`nested_pending`]): once those of the outermost ones admitted
    /// nothing more, so that an outer copy is a call before the copies it
    /// holds are tried.
    evidence_nested: Option<std::rc::Rc<FxHashSet<(u32, u32)>>>,
    /// The module's line evidence, where the scan records the prototype of
    /// each body it enters.
    lines: Option<std::rc::Rc<Evidence>>,
    /// In a probe: the matches of each evidence helper (by binder) in each
    /// function body, with the helper's prototype.
    probed: FxHashMap<(Option<FnPtr>, RcLocal), (usize, Option<usize>)>,
    /// In a probe: the calls of each evidence helper already rebuilt in
    /// each function body.
    rebuilt: FxHashMap<(Option<FnPtr>, RcLocal), usize>,
}

/// The rounds in which helpers below the readability floor are matched
/// (plan E1, [`Target::evidence`]), once every other target is stable.
#[derive(Default, Clone)]
enum EvidenceRound {
    /// An ordinary iteration: evidence targets are not tried.
    #[default]
    Off,
    /// Each evidence target is tried in every function where line info
    /// shows copies of its helper, and its matches are counted there,
    /// nothing rewritten.
    Probe,
    /// The helpers whose matches in a function, with the calls of them
    /// already rebuilt there, are exactly its copies there are rebuilt in
    /// it (by body and binder); none of the others.
    Admit(std::rc::Rc<FxHashSet<(Option<FnPtr>, RcLocal)>>),
}

/// The pairs of a function body and an evidence helper the count oracle
/// admits after a probe ([`evidence::admitted`]).
fn admitted_pairs(progress: &Progress) -> FxHashSet<(Option<FnPtr>, RcLocal)> {
    let Some(lines) = &progress.lines else { return FxHashSet::default() };
    let pairs: Vec<_> = progress.probed.iter().collect();
    let counts: Vec<evidence::Probed> = pairs
        .iter()
        .map(|&(key, &(hits, proto))| {
            let caller = lines.caller(key.0);
            evidence::Probed {
                caller,
                helper: proto,
                hits,
                rebuilt: progress.rebuilt.get(key).copied().unwrap_or(0),
                folded_left: proto.map_or(0, |helper| evidence::folded_left(&lines.copies, caller, helper)),
            }
        })
        .collect();
    let admit = evidence::admitted(&lines.copies, &counts);
    let mut admitted = FxHashSet::default();
    for (((function, binder), _), (count, admit)) in pairs.into_iter().zip(counts.iter().zip(admit)) {
        let (copies, nested) = match (count.caller, count.helper) {
            (Some(caller), Some(helper)) => (
                lines.copies.copies(Some(caller), helper) as usize,
                lines.copies.nested_copies.get(&(caller as u32, helper as u32)).copied().unwrap_or(0),
            ),
            _ => (0, 0),
        };
        let agrees = count.hits > 0
            && count.folded_left == 0
            && count.caller.zip(count.helper).is_some_and(|(caller, helper)| evidence::counts_agree(&lines.copies, caller, helper, count.hits + count.rebuilt));
        crate::telemetry::count(if agrees { "evidence_admitted_pairs" } else { "evidence_refused_pairs" }, 1);
        if !agrees {
            crate::reconstruction_stats::refuse_site("evidence_count_mismatch");
        }
        if crate::env_flag!("MEDAL_TRACE_EVIDENCE") {
            eprintln!(
                "EVIDENCE caller=p{:?} helper={} proto=p{:?} hits={} rebuilt={} copies={copies}+{nested} folded_left={} admit={admit}",
                count.caller, binder, count.helper, count.hits, count.rebuilt, count.folded_left
            );
        }
        if admit {
            admitted.insert((*function, binder.clone()));
        }
    }
    admitted
}

/// The calls of the helpers bound to `binders` that a de-inliner rebuilt in
/// `stmts`, nested blocks and function bodies aside, added to `out` under
/// `function`.
pub(crate) fn count_rebuilt_calls(
    stmts: &[Statement],
    binders: &FxHashSet<RcLocal>,
    function: Option<FnPtr>,
    out: &mut FxHashMap<(Option<FnPtr>, RcLocal), usize>,
) {
    fn visit(value: &RValue, binders: &FxHashSet<RcLocal>, function: Option<FnPtr>, out: &mut FxHashMap<(Option<FnPtr>, RcLocal), usize>) {
        if let RValue::Call(call) | RValue::Select(Select::Call(call)) = value
            && call.rebuilt.is_some()
            && let RValue::Local(callee) = call.value.as_ref()
            && binders.contains(callee)
        {
            *out.entry((function, callee.clone())).or_default() += 1;
        }
        if matches!(value, RValue::Closure(_)) {
            return;
        }
        value.visit_rvalues(&mut |child| {
            visit(child, binders, function, out);
            true
        });
    }
    for statement in stmts {
        if let Statement::Call(call) = statement
            && call.rebuilt.is_some()
            && let RValue::Local(callee) = call.value.as_ref()
            && binders.contains(callee)
        {
            *out.entry((function, callee.clone())).or_default() += 1;
        }
        visit_stmt_rvalues(statement, &mut |value| {
            visit(value, binders, function, out);
            true
        });
    }
}

/// The pairs of a function's prototype and an evidence helper whose copies
/// there sit inside copies of other helpers still in its code, helpers
/// calling it: such an outer copy is a call only once the copies it holds
/// are (`findChild` calling `warnMissing`). An outer copy rebuilt as a call
/// took the copies it held into its helper's body.
fn nested_pending(body: &Block, lines: &Evidence, targets: &[Target]) -> FxHashSet<(u32, u32)> {
    type Rebuilt = FxHashMap<(Option<FnPtr>, RcLocal), usize>;
    fn closures(value: &RValue, binders: &FxHashSet<RcLocal>, rebuilt: &mut Rebuilt) {
        if let RValue::Closure(closure) = value {
            walk(&closure.function.0.lock().body.0, Some(Arc::as_ptr(&closure.function.0)), binders, rebuilt);
            return;
        }
        value.visit_rvalues(&mut |child| {
            closures(child, binders, rebuilt);
            true
        });
    }
    fn walk(stmts: &[Statement], function: Option<FnPtr>, binders: &FxHashSet<RcLocal>, rebuilt: &mut Rebuilt) {
        count_rebuilt_calls(stmts, binders, function, rebuilt);
        for statement in stmts {
            for block in nested_blocks(statement) {
                walk(&block.lock().0, function, binders, rebuilt);
            }
            visit_stmt_rvalues(statement, &mut |value| {
                closures(value, binders, rebuilt);
                true
            });
        }
    }
    let copies = &lines.copies;
    let evidence: FxHashSet<u32> = targets.iter().filter(|target| target.evidence).filter_map(|target| target.proto).map(|proto| proto as u32).collect();
    let candidates: Vec<(u32, u32, u32)> = copies.nested.iter().copied().filter(|(_, _, inner)| evidence.contains(inner)).collect();
    if candidates.is_empty() {
        return FxHashSet::default();
    }
    let target_of: FxHashMap<u32, &Target> = targets.iter().filter_map(|target| Some((target.proto? as u32, target))).collect();
    let candidates: Vec<(u32, u32, u32)> = candidates.into_iter().filter(|(_, outer, inner)| {
        target_of.get(outer).zip(target_of.get(inner)).is_some_and(|(outer, inner)| block_reads_local(&outer.pat, &inner.f_local))
    }).collect();
    let binders: FxHashSet<RcLocal> = candidates.iter().filter_map(|(_, outer, _)| target_of.get(outer).map(|target| target.f_local.clone())).collect();
    let mut rebuilt = FxHashMap::default();
    walk(&body.0, None, &binders, &mut rebuilt);
    let function_of: FxHashMap<u32, Option<FnPtr>> = lines.protos.borrow().iter()
        .filter_map(|(&function, proto)| Some((proto.as_ref().copied()? as u32, Some(function))))
        .chain(std::iter::once((copies.main as u32, None)))
        .collect();
    candidates.into_iter().filter(|&(caller, outer, _)| {
        let binder = &target_of[&outer].f_local;
        let Some(&function) = function_of.get(&caller) else { return true };
        let left = copies.copies(Some(caller as usize), outer as usize)
            + copies.nested_copies.get(&(caller, outer)).copied().unwrap_or(0);
        rebuilt.get(&(function, binder.clone())).copied().unwrap_or(0) < left as usize
    }).map(|(caller, _, inner)| (caller, inner)).collect()
}

/// The local a wrapper pattern calls: a body that is one call of another
/// local, as a statement or returned (`updateChildren(node, parent,
/// children)`). Its copy is that call, which a call written by hand is too;
/// the count oracle tells them apart, and a call a de-inliner rebuilt never
/// stands for a copy of it.
fn wrapped_callee(pattern: &[Statement]) -> Option<&RcLocal> {
    let call = match pattern {
        [Statement::Call(call)] => call,
        [Statement::Return(ret)] => match ret.values.as_slice() {
            [RValue::Call(call)] | [RValue::Select(Select::Call(call))] => call,
            _ => return None,
        },
        _ => return None,
    };
    match call.value.as_ref() {
        RValue::Local(callee) => Some(callee),
        _ => None,
    }
}

/// Whether `stmts` holds a call of `callee` a de-inliner rebuilt (function
/// bodies aside).
fn holds_rebuilt_call(stmts: &[Statement], callee: &RcLocal) -> bool {
    let binders = FxHashSet::from_iter([callee.clone()]);
    let mut out = FxHashMap::default();
    count_rebuilt_calls(stmts, &binders, None, &mut out);
    !out.is_empty() || stmts.iter().any(|statement| {
        let mut found = false;
        for block in nested_blocks(statement) {
            found |= holds_rebuilt_call(&block.lock().0, callee);
        }
        found
    })
}

/// Whether line info shows `window` holds none of the helper's code (its
/// lines `helper`): Luau `-O2` keeps the callee's lines on a copy, so a
/// window whose nodes carry lines, none of them the helper's, is code
/// written out (`a + (b - a) * t` beside a copy of `lerp`).
fn written_elsewhere(window: &[Statement], helper: crate::source_lines::SourceLines) -> bool {
    use crate::source_lines::{SourceLines, statement, value};
    // Whether a node of `stmts` carries the helper's lines; `known`: any lines.
    fn walk(stmts: &[Statement], helper: SourceLines, known: &mut bool) -> bool {
        stmts.iter().any(|node| {
            let mut lines = statement(node);
            node.visit_rvalues(&mut |item| {
                lines.merge(value(item));
                true
            });
            *known |= lines.known();
            lines.overlaps(helper) || nested_blocks(node).iter().any(|block| walk(&block.lock().0, helper, known))
        })
    }
    let mut known = false;
    helper.known() && !walk(window, helper, &mut known) && known
}

/// The stores a helper's body opens with into a table parameter
/// (`data.Name = name`), which in a copy the SSA fold took into the
/// argument's constructor (`local data = {..., Name = "Honey"}` for
/// `pushSet("Honey", {...})`): a constructor's trailing entries with those
/// keys become stores again, so the copy unifies. Where no call is
/// rebuilt, [`refold_entry_stores`] folds them back. The keys taken out of
/// each table.
fn unfold_helper_entry_stores(body: &mut Block) -> FxHashMap<RcLocal, FxHashSet<Vec<u8>>> {
    fn each_block(stmts: &[Statement], visit: &mut impl FnMut(&[Statement])) {
        visit(stmts);
        for statement in stmts {
            for block in nested_blocks(statement) {
                each_block(&block.lock().0, visit);
            }
            statement.traverse_rvalues_ref(&mut |value| {
                if let RValue::Closure(closure) = value {
                    each_block(&closure.function.0.lock().body.0, visit);
                }
            });
        }
    }
    let field_store = |statement: &Statement| match statement {
        Statement::Assign(store) if !store.prefix && store.left.len() == 1 && store.right.len() == 1 => match &store.left[0] {
            LValue::Index(index) => match (index.left.as_ref(), index.right.as_ref()) {
                (RValue::Local(base), RValue::Literal(Literal::String(key))) => Some((base.clone(), key.clone())),
                _ => None,
            },
            _ => None,
        },
        _ => None,
    };
    let mut keys: FxHashSet<Vec<u8>> = FxHashSet::default();
    each_block(&body.0, &mut |stmts| {
        for statement in stmts {
            if let Statement::Assign(declaration) = statement
                && declaration.prefix
                && let [RValue::Closure(closure)] = declaration.right.as_slice()
            {
                let function = closure.function.0.lock();
                let mut leading = function.body.0.iter().map_while(|statement| field_store(statement));
                if let Some((base, key)) = leading.next()
                    && function.parameters.contains(&base)
                {
                    keys.insert(key);
                    keys.extend(leading.take_while(|(other, _)| *other == base).map(|(_, key)| key));
                }
            }
        }
    });
    let mut unfolded = FxHashMap::default();
    if keys.is_empty() {
        return unfolded;
    }
    fn unfold(stmts: &mut Vec<Statement>, keys: &FxHashSet<Vec<u8>>, unfolded: &mut FxHashMap<RcLocal, FxHashSet<Vec<u8>>>) {
        let mut index = 0;
        while index < stmts.len() {
            if let Statement::Assign(declaration) = &mut stmts[index]
                && declaration.prefix
                && let [LValue::Local(object)] = declaration.left.as_slice()
                && let [RValue::Table(table)] = declaration.right.as_mut_slice()
            {
                let object = object.clone();
                let kept = table.0.len()
                    - table.0.iter().rev().take_while(|(key, _)| matches!(key, Some(RValue::Literal(Literal::String(key))) if keys.contains(key))).count();
                let stores: Vec<Statement> = table.0.split_off(kept).into_iter().map(|(key, value)| {
                    if let Some(RValue::Literal(Literal::String(key))) = &key {
                        unfolded.entry(object.clone()).or_insert_with(FxHashSet::default).insert(key.clone());
                    }
                    Assign::new(vec![LValue::Index(crate::Index::new(RValue::Local(object.clone()), key.unwrap()))], vec![value]).into()
                }).collect();
                let after = index + 1;
                index += stores.len();
                stmts.splice(after..after, stores);
            }
            for block in nested_blocks(&stmts[index]) {
                unfold(&mut block.lock().0, keys, unfolded);
            }
            stmts[index].traverse_rvalues(&mut |value| {
                if let RValue::Closure(closure) = value {
                    unfold(&mut closure.function.0.lock().body.0, keys, unfolded);
                }
            });
            index += 1;
        }
    }
    unfold(&mut body.0, &keys, &mut unfolded);
    unfolded
}

/// The stores [`unfold_helper_entry_stores`] took out of a constructor that
/// still follow it: entries again.
fn refold_entry_stores(stmts: &mut Vec<Statement>, unfolded: &FxHashMap<RcLocal, FxHashSet<Vec<u8>>>) {
    let mut index = 0;
    while index < stmts.len() {
        if let Statement::Assign(declaration) = &stmts[index]
            && declaration.prefix
            && let [LValue::Local(object)] = declaration.left.as_slice()
            && let [RValue::Table(_)] = declaration.right.as_slice()
            && let Some(keys) = unfolded.get(object)
        {
            let object = object.clone();
            while let Some(Statement::Assign(store)) = stmts.get(index + 1)
                && !store.prefix
                && let ([LValue::Index(target)], [_]) = (store.left.as_slice(), store.right.as_slice())
                && matches!(target.left.as_ref(), RValue::Local(base) if *base == object)
                && matches!(target.right.as_ref(), RValue::Literal(Literal::String(key)) if keys.contains(key))
            {
                let Statement::Assign(store) = stmts.remove(index + 1) else { unreachable!() };
                let Some(LValue::Index(target)) = store.left.into_iter().next() else { unreachable!() };
                let Statement::Assign(declaration) = &mut stmts[index] else { unreachable!() };
                let RValue::Table(table) = &mut declaration.right[0] else { unreachable!() };
                table.0.push((Some(*target.right), store.right.into_iter().next().unwrap()));
            }
        }
        for block in nested_blocks(&stmts[index]) {
            refold_entry_stores(&mut block.lock().0, unfolded);
        }
        stmts[index].traverse_rvalues(&mut |value| {
            if let RValue::Closure(closure) = value {
                refold_entry_stores(&mut closure.function.0.lock().body.0, unfolded);
            }
        });
        index += 1;
    }
}

/// The statement blocks `statement` holds, function bodies aside.
fn nested_blocks(statement: &Statement) -> Vec<Arc<Mutex<Block>>> {
    match statement {
        Statement::If(branch) => vec![branch.then_block.clone(), branch.else_block.clone()],
        Statement::While(node) => vec![node.block.clone()],
        Statement::Repeat(node) => vec![node.block.clone()],
        Statement::NumericFor(node) => vec![node.block.clone()],
        Statement::GenericFor(node) => vec![node.block.clone()],
        _ => Vec::new(),
    }
}

/// A function only ever called, all of whose calls Luau `-O2` inlined: an
/// anonymous function literal capturing nothing (`local scramble =
/// function(v, key) ... end`). The SSA inliner deletes such a dead
/// declaration as before, but keeps it aside in its function's
/// [`Function::orphans`], where it counts as no use of anything, so every
/// analysis sees the tree it saw. Its copies may rebuild calls of it; only
/// then does the declaration go back, at the top level of that body right
/// before the first statement calling it ([`materialize_orphans`]). Line
/// info must show its code inlined somewhere
/// ([`Function::inlined_by_compiler`]); capturing nothing, it may be
/// declared anywhere in that body, and only ever called, its object is
/// seen by no code.
struct Orphan {
    binder: RcLocal,
    function: Arc<Mutex<Function>>,
    /// The function whose body held the declaration, `None` for the chunk.
    scope: Option<FnPtr>,
    scope_function: Option<Arc<Mutex<Function>>>,
    /// The first orphan it is a twin of ([`twins`]), in any function: a
    /// function's own one stands for its code ([`function_scope`]).
    twin: usize,
}

/// The orphans kept aside by `body`'s functions, nested ones included,
/// those of the chunk first (`chunk`).
fn collect_orphans(body: &Block, chunk: &[(RcLocal, Closure)], nested: bool) -> Vec<Orphan> {
    fn walk(stmts: &[Statement], out: &mut Vec<(Orphan, Closure)>) {
        for statement in stmts {
            statement.traverse_rvalues_ref(&mut |value| {
                if let RValue::Closure(closure) = value {
                    let function = closure.function.0.lock();
                    for (index, (binder, orphan)) in function.orphans.iter().enumerate() {
                        if function.orphans[..index].iter().any(|(_, earlier)| twins(earlier, orphan)) {
                            continue;
                        }
                        out.push((
                            Orphan {
                                binder: binder.clone(),
                                function: orphan.function.0.clone(),
                                scope: Some(Arc::as_ptr(&closure.function.0)),
                                scope_function: Some(closure.function.0.clone()),
                                twin: 0,
                            },
                            orphan.clone(),
                        ));
                    }
                    walk(&function.body.0, out);
                }
            });
            match statement {
                Statement::If(branch) => {
                    walk(&branch.then_block.lock().0, out);
                    walk(&branch.else_block.lock().0, out);
                }
                Statement::While(node) => walk(&node.block.lock().0, out),
                Statement::Repeat(node) => walk(&node.block.lock().0, out),
                Statement::NumericFor(node) => walk(&node.block.lock().0, out),
                Statement::GenericFor(node) => walk(&node.block.lock().0, out),
                _ => {}
            }
        }
    }
    let mut found: Vec<(Orphan, Closure)> = chunk
        .iter()
        .enumerate()
        .filter(|&(index, (_, closure))| !chunk[..index].iter().any(|(_, earlier)| twins(earlier, closure)))
        .map(|(_, (binder, closure))| {
            let orphan = Orphan { binder: binder.clone(), function: closure.function.0.clone(), scope: None, scope_function: None, twin: 0 };
            (orphan, closure.clone())
        })
        .collect();
    if nested {
        walk(&body.0, &mut found);
    }
    // The twin classes across functions, by prototype: the same locals
    // captured, a function's own by value or its upvalue's cell alike.
    let captured = |literal: &Closure| literal.upvalues.iter().map(|(Upvalue::Copy(local) | Upvalue::Ref(local))| local.clone()).collect::<Vec<_>>();
    let mut classes: FxHashMap<usize, Vec<usize>> = FxHashMap::default();
    for index in 0..found.len() {
        let literal = &found[index].1;
        let proto = literal.function.0.lock().bytecode_proto_id;
        let first = proto
            .and_then(|proto| classes.get(&proto))
            .and_then(|class| class.iter().copied().find(|&first| captured(&found[first].1) == captured(literal)));
        found[index].0.twin = first.unwrap_or_else(|| {
            if let Some(proto) = proto {
                classes.entry(proto).or_default().push(index);
            }
            index
        });
    }
    found.into_iter().map(|(orphan, _)| orphan).collect()
}

/// Two literals one function kept aside alike: the same prototype with the
/// same captures (each copy of a caller inlined there made its own, `local
/// a = run(function() ... end)` twice). Only ever called, they are one
/// target; each call rebuilt takes one of them.
fn twins(a: &Closure, b: &Closure) -> bool {
    a.upvalues == b.upvalues
        && (Arc::ptr_eq(&a.function.0, &b.function.0) || {
            let proto = a.function.0.lock().bytecode_proto_id;
            proto.is_some() && proto == b.function.0.lock().bytecode_proto_id
        })
}

/// Each orphan a call of which was rebuilt goes back into its body
/// ([`Orphan`]), right before the first top-level statement reading it,
/// and leaves the side table; whether one did.
fn materialize_orphans(body: &mut Block, chunk: &mut Vec<(RcLocal, Closure)>, orphans: &[Orphan], used: &FxHashSet<RcLocal>) -> bool {
    let mut materialized = false;
    for orphan in orphans.iter().filter(|orphan| used.contains(&orphan.binder)) {
        let mut scope_function = orphan.scope_function.as_ref().map(|function| function.lock());
        let (stmts, table) = match &mut scope_function {
            Some(function) => {
                let function = &mut **function;
                (&mut function.body.0, &mut function.orphans)
            }
            None => (&mut body.0, &mut *chunk),
        };
        let Some(at) = table.iter().position(|(binder, _)| *binder == orphan.binder) else { continue };
        let (binder, closure) = table.remove(at);
        let reads = count_local_reads(stmts, &binder);
        if reads == 0 {
            // Its calls went with a later rewrite: it stays aside.
            table.insert(at, (binder, closure));
            continue;
        }
        // Read as the argument of a call (the callback a copy called in
        // place, `activate("Garden", function() ... end)`), once for it and
        // each twin: the literal goes back there, where Luau evaluated it.
        let literals: Vec<Closure> = std::iter::once(closure.clone())
            .chain(table.iter().filter(|(_, other)| twins(other, &closure)).map(|(_, twin)| twin.clone()))
            .collect();
        materialized = true;
        if reads <= literals.len()
            && literals[..reads].iter().all(|literal| stmts.iter_mut().any(|statement| pass_as_argument(statement, &binder, literal)))
        {
            table.retain(|(_, other)| !twins(other, &closure));
            continue;
        }
        let Some(first) = stmts.iter().position(|statement| count_local_reads(std::slice::from_ref(statement), &binder) > 0) else {
            continue;
        };
        let mut declaration = Assign::new(vec![LValue::Local(binder)], vec![RValue::Closure(closure)]);
        declaration.prefix = true;
        stmts.insert(first, declaration.into());
    }
    materialized
}

/// Puts `closure` in place of the read of `binder` that is an argument of a
/// call in `statement`, outside any function literal; whether there was one.
fn pass_as_argument(statement: &mut Statement, binder: &RcLocal, closure: &Closure) -> bool {
    fn in_value(value: &mut RValue, binder: &RcLocal, closure: &Closure) -> bool {
        if let RValue::Closure(_) = value {
            return false;
        }
        if let RValue::Call(call) | RValue::Select(Select::Call(call)) = value {
            for argument in &mut call.arguments {
                if matches!(argument, RValue::Local(read) if read == binder) {
                    *argument = RValue::Closure(closure.clone());
                    return true;
                }
            }
        }
        let mut done = false;
        value.visit_rvalues_mut(&mut |child| {
            done = in_value(child, binder, closure);
            !done
        });
        done
    }
    let mut done = false;
    statement.visit_rvalues_mut(&mut |value| {
        done = in_value(value, binder, closure);
        !done
    });
    if !done {
        for block in nested_blocks(statement) {
            for inner in block.lock().0.iter_mut() {
                if pass_as_argument(inner, binder, closure) {
                    return true;
                }
            }
        }
    }
    done
}

/// The scan of an iteration that rewrote nothing, as the next one, which
/// starts on the very same tree with the same targets, sees it: the targets
/// it tried at every position of their scope (`tried`, and every target in
/// the bodies of `everywhere`), and where their own matchers found a site
/// (`found`). Elsewhere such a matcher finds none again, so the assignment
/// phase entered then goes straight to its store matcher, while the block
/// is as the previous scan saw it: no site rewritten in it or below it yet,
/// and no closure in the target's pattern, whose body a rewrite elsewhere
/// may change (`with_closure`).
struct Rescan {
    tried: Vec<bool>,
    with_closure: Vec<bool>,
    everywhere: FxHashSet<Option<FnPtr>>,
    found: FxHashSet<(usize, usize, usize)>,
}

pub fn deinline(body: &mut Block) {
    deinline_orphans_in(body, &mut Vec::new(), false);
}

/// [`deinline`] with the chunk's orphans ([`Orphan`]); nested functions
/// hold theirs.
pub fn deinline_with_orphans(body: &mut Block, chunk_orphans: &mut Vec<(RcLocal, Closure)>) {
    deinline_orphans_in(body, chunk_orphans, true);
}

/// SSA cannot prove that an incoming cell is immutable across other functions,
/// so helpers can retain `local snapshot = captured` where their inlined copies
/// read `captured` directly. Normalize only that proved-stable scalar shape,
/// before helper patterns and site windows are cached. A single-use closure
/// snapshot can move to an adjacent argument only when all its captures stay fixed.
fn normalize_stable_capture_snapshots(body: &mut Block, captures: &crate::deinline_safety::CaptureSafety) -> bool {
    if !captures.unique_function_bodies() { return false; }
    let usage = crate::inline_temps::collect_usage(body);
    let mut aliases = FxHashMap::default();
    fn walk(body: &mut Block, captures: &crate::deinline_safety::CaptureSafety,
        usage: &FxHashMap<RcLocal, crate::inline_temps::Usage>, aliases: &mut FxHashMap<RcLocal, RcLocal>,
        visited: &mut FxHashSet<FnPtr>) -> bool {
        body.0.retain(|statement| {
            let Statement::Assign(assign) = statement else { return true };
            let ([LValue::Local(snapshot)], [RValue::Local(source)]) =
                (assign.left.as_slice(), assign.right.as_slice()) else { return true };
            let named = snapshot.0.0.lock().0.is_some();
            if !assign.prefix || assign.parallel || assign.compound || snapshot == source
                || snapshot.preserve_binding()
                || (named && !crate::inline_temps::is_generated_temp(snapshot))
                || !captures.uncaptured(snapshot) || captures.uncaptured(source)
                || !captures.never_reassigned(source)
                || !usage.get(snapshot).is_some_and(|u| u.writes == 1 && u.reads == 1 && !u.captured)
                || !usage.get(source).is_some_and(|u| u.writes <= 1)
            { return true; }
            aliases.insert(snapshot.clone(), source.clone());
            false
        });
        let mut changed = false;
        let mut at = 0;
        while at + 1 < body.len() {
            let argument = (|| {
                let (snapshot, value, argument) = leading_scalar_snapshot(&body.0[at..])?;
                let RValue::Closure(closure) = value else { return None };
                if !captures.uncaptured(snapshot) || !captures.never_reassigned(snapshot)
                    || !usage.get(snapshot).is_some_and(|u| u.writes == 1 && u.reads == 1 && !u.captured)
                    || closure.upvalues.iter().any(|capture| {
                        let (Upvalue::Copy(local) | Upvalue::Ref(local)) = capture;
                        local == snapshot || !captures.never_reassigned(local)
                    })
                { return None; }
                // Keep prospective helper binders available to target discovery.
                let function = closure.function.lock();
                if function.name.is_some() || function.retain_for_reconstruction || function.inlined_by_compiler {
                    return None;
                }
                drop(function);
                let mutable = |local: &RcLocal| !captures.never_reassigned(local);
                crate::evaluation_order::can_sink_with_summary(&body[at + 1], snapshot, value,
                    &mutable, &|_| false, crate::effects::summarize(value, &mutable)).then_some(argument)
            })();
            if let Some(argument) = argument {
                let Statement::Assign(mut declaration) = std::mem::replace(&mut body[at], Statement::Empty(crate::Empty {}))
                    else { unreachable!() };
                let Statement::Call(call) = &mut body[at + 1] else { unreachable!() };
                call.arguments[argument] = declaration.right.pop().unwrap();
                crate::node_origins::inlined(&mut call.arguments[argument]);
                changed = true;
            }
            at += 1;
        }
        if changed { body.0.retain(|statement| !matches!(statement, Statement::Empty(_))); }
        for statement in &mut body.0 {
            crate::inline_temps::collect_closures_in_statement(statement, &mut |closure| {
                if visited.insert(Arc::as_ptr(&closure.function.0)) {
                    changed |= walk(&mut closure.function.lock().body, captures, usage, aliases, visited);
                }
            });
            for nested in nested_blocks(statement) {
                changed |= walk(&mut nested.lock(), captures, usage, aliases, visited);
            }
        }
        changed
    }
    let changed = walk(body, captures, &usage, &mut aliases, &mut FxHashSet::default());
    if aliases.is_empty() { return changed; }
    // Sources are captured and destinations are not, so this map has no chains
    // and cannot redirect a write or alter a closure's Copy/Ref capture list.
    crate::replace_locals::replace_locals(body, &aliases);
    true
}

/// [`deinline_with_orphans`], where `nested` says whether a function of
/// the chunk may hold orphans of its own (else none is looked for).
pub fn deinline_orphans_in(body: &mut Block, chunk_orphans: &mut Vec<(RcLocal, Closure)>, nested: bool) {
    while deinline_orphans_in_with_literal_numbers(body, chunk_orphans, nested, false) {}
}

/// `literal_numbers` requires number constants to retain their literal spelling,
/// rather than becoming optional environment reads such as `math.pi`.
///
/// Whether a function literal kept aside went back into the tree: its body
/// is scanned as any function's on the next pass, with the helpers in scope
/// where it now stands.
pub fn deinline_orphans_in_with_literal_numbers(body: &mut Block, chunk_orphans: &mut Vec<(RcLocal, Closure)>,
    nested: bool, literal_numbers: bool) -> bool {
    let orphans = if nested || !chunk_orphans.is_empty() { collect_orphans(body, chunk_orphans, nested) } else { Vec::new() };
    // What line info shows of the inlined copies (E1), if the chunk has any.
    let copies = evidence::current();
    // Every rewrite needs a target; the module-wide censuses below are only
    // worth building when some helper passes the per-declaration gates.
    if !any_structural_target(body, copies.as_deref()) && orphans.is_empty() {
        crate::telemetry::count("skipped_without_targets", 1);
        return false;
    }
    let census = |body: &Block| crate::deinline_safety::CaptureSafety::new(body).with_literal_numbers(literal_numbers);
    let mut captures = census(body);
    if !captures.complete() || captures.dynamic_environment() || captures.call_frames_untracked() {
        crate::telemetry::count("skipped_without_targets", 1);
        return false;
    }
    // Detached orphan bodies are not part of this census's capture inventory.
    if orphans.is_empty() {
        if normalize_stable_capture_snapshots(body, &captures) {
            captures = census(body);
        }
        if crate::fold_import_callees::fold_literal_number_import_callees(body, &captures) {
            captures = census(body);
        }
    }
    // Stores taken out of constructors for copies to unify, folded back
    // below where no call took them.
    let unfolded = if orphans.is_empty() { unfold_helper_entry_stores(body) } else { FxHashMap::default() };
    if !unfolded.is_empty() {
        captures = census(body);
    }
    // What each literal captures, so no rewrite changes whether Luau shares
    // it (`literal_sharing`).
    let _sharing = crate::literal_sharing::enter(body, chunk_orphans);
    // Helpers every call of which returns exactly one value, read off the
    // declarations before any rewrite can replace one (`local f = factory()`
    // no longer shows `f`'s body). Only their calls may move into a place
    // that takes every value (`return f()`); unknown arity keeps the local.
    let mut single_valued: FxHashSet<RcLocal> = FxHashSet::default();
    each_closure_decl(&body.0, &mut |binder, function| {
        if returns_exactly_one(&function.lock().body.0) {
            single_valued.insert(binder.clone());
        }
    });
    for orphan in &orphans {
        if returns_exactly_one(&orphan.function.lock().body.0) {
            single_valued.insert(orphan.binder.clone());
        }
    }
    let orphan_twins = std::rc::Rc::new(orphans.iter().map(|orphan| (orphan.binder.clone(), orphan.twin)).collect::<FxHashMap<_, _>>());
    // The entry budget census describes the unchanged first iteration too.
    // Later iterations rebuild it after rewriting; no mutable-tree facts are
    // retained across a revision, and this summary owns only numeric IDs.
    let mut initial_captures = Some(std::rc::Rc::new(captures));
    let search = std::rc::Rc::new(crate::deinline_safety::SearchBudget::default());
    let lines = copies.map(|copies| std::rc::Rc::new(Evidence { copies, protos: Default::default() }));
    // The evidence rounds (E1) have a budget of their own, so the targets
    // above the floor search as they would without line evidence.
    let evidence_search = std::rc::Rc::new(crate::deinline_safety::SearchBudget::default());
    let mut evidence_round = EvidenceRound::Off;
    let mut evidence_nested: Option<std::rc::Rc<FxHashSet<(u32, u32)>>> = None;
    let mut converted: FxHashSet<RcLocal> = FxHashSet::default();
    // P4 perf: the write-once census is INVARIANT across fixed-point iterations for
    // the only thing we query — TARGET BINDERS (a `local f = function…end` local,
    // declared exactly once). De-inline emits reads of binders and writes to
    // result-registers, never a new write to a function-local binder, and a target
    // binder's own decl is never inside a removed region (`body_unsafe` refuses
    // closure-bearing bodies). So a binder's queried write count never changes;
    // compute the census ONCE here rather than re-traversing the whole module
    // inside `collect_targets` on every iteration (the +50% regression P4 caused).
    // Computing on the original body is also strictly CONSERVATIVE: de-inline only
    // removes statements, so the effective count can only drop — meaning the once-
    // map can over-refuse a pathological reassigned-then-inlined binder but can
    // NEVER wrongly admit one.
    let mut write_counts: FxHashMap<RcLocal, usize> = FxHashMap::default();
    {
        let _span = crate::telemetry::Span::new("D_WRITE_CENSUS");
        crate::expr_deinline::collect_write_counts(&body.0, &mut write_counts);
        crate::telemetry::count("bindings", write_counts.len() as u64);
    }
    // The module's pure helpers (plan E2), which fold variants' equations
    // may fold through: only with line evidence, which admits those.
    let pure = lines.as_ref().map(|_| {
        let mut declarations = Vec::new();
        each_closure_decl(&body.0, &mut |binder, function| declarations.push((binder.clone(), function.clone())));
        std::rc::Rc::new(fold::PureHelpers::of(&declarations, &write_counts))
    });
    // What the previous iteration rewrote: it decides which targets can match
    // anew (`Target::focused`).
    let mut previous: Option<Progress> = None;
    // Values stored into a local the caller has (`match_assigned_value`) are
    // matched only once everything else is stable. Such a store may be the
    // leaf of an enclosing helper inlined around the copy, whose own body
    // holds that leaf as a `return`, which never rebuilds the same way:
    // rebuilding the inner call first would hide the outer copy.
    let mut assign_phase = false;
    let mut entering_assign_phase = false;
    // The fully folded copies of pure helpers are rebuilt once, when every
    // other target is stable, before the evidence rounds
    // ([`constant_copies`]).
    let mut constant_copies_done = false;
    // The targets of an iteration that rewrote nothing, and the census of the
    // tree as it stands while no rewrite followed it: collecting on the same
    // tree gives them again. What that iteration's scan tried goes to the
    // next one ([`Rescan`]).
    let mut unchanged_targets: Option<Vec<Target>> = None;
    let mut rescan: Option<Rescan> = None;
    let mut current_captures: Option<std::rc::Rc<crate::deinline_safety::CaptureSafety>> = None;
    // What collecting found for each helper whose code no rewrite changed
    // since, and the targets of the last collection.
    let mut helper_cache = HelperCache::default();
    let mut last_targets: Option<Vec<Target>> = None;
    for _ in 0..64 {
        dprof::inc(&dprof::ITERATIONS, 1);
        crate::telemetry::count("iterations", 1);
        let targets = {
            let _t = dprof::T::new(&dprof::COLLECT_TARGETS_US);
            let _span = crate::telemetry::Span::new("D_COLLECT_TARGETS");
            let mut targets = match unchanged_targets.take() {
                Some(targets) => {
                    // What the previous scan of this tree tried and found.
                    // It rewrote nothing: a target outside its focus could
                    // not match anew there ([`Target::focused`]), nor on the
                    // same tree now. Every target counts as tried but the
                    // late ones, which wait for the assignment phase.
                    let tried = targets.iter().map(|target| !target.late() || target.assigns).collect();
                    let with_closure = targets.iter().map(|target| block_has_closure(&target.pat)).collect();
                    rescan = previous.as_mut().map(|previous| Rescan {
                        tried,
                        with_closure,
                        everywhere: previous.revisit.clone(),
                        found: std::mem::take(&mut previous.found),
                    });
                    targets
                }
                None => {
                    let captures = initial_captures.take().unwrap_or_else(|| {
                        let _span = crate::telemetry::Span::new("D_ROUND_CENSUS");
                        std::rc::Rc::new(census(body))
                    });
                    current_captures = Some(captures.clone());
                    if let Some(last) = last_targets.take() {
                        helper_cache.keep_targets(last);
                    }
                    let mut targets = collect_targets(body, &write_counts, &single_valued, captures, lines.as_ref(), pure.as_ref(), &orphans, &mut helper_cache);
                    crate::telemetry::count("accepted_targets", targets.len() as u64);
                    // The budget counts helpers: a value helper's discard
                    // variant shares its definition. Helpers line evidence
                    // admits have one of their own.
                    let helpers = |evidence: bool| {
                        targets
                            .iter()
                            .filter(|target| {
                                target.evidence == evidence
                                    && !target.discarded
                                    && !target.hosted_only
                                    && target.inferred.is_none()
                                    && target.fold.is_none()
                                    && !target.earlier_body
                            })
                            .count()
                    };
                    if helpers(false) > 256 {
                        crate::telemetry::count("target_budget_exhausted", 1);
                        break;
                    }
                    if helpers(true) > 256 {
                        crate::telemetry::count("evidence_target_budget_exhausted", 1);
                        targets.retain(|target| !target.evidence);
                    }
                    targets
                }
            };
            let evidence_on = !matches!(evidence_round, EvidenceRound::Off);
            for target in &mut targets {
                target.search = if evidence_on { evidence_search.clone() } else { search.clone() };
                target.assigns = assign_phase || evidence_on;
                if entering_assign_phase {
                    // Only a value helper can match anew, through a store,
                    // or a late target ([`Target::late`]).
                    target.focused = target.kind == TKind::Value || target.late();
                } else if let Some(previous) = &previous {
                    target.focused = target.cps_loop_return
                        || previous.contested.contains(&target.f_local)
                        || previous.bodies.contains(&Some(target.func_ptr))
                        || previous.binders.iter().any(|binder| block_reads_local(&target.pat, binder));
                }
            }
            targets
        };
        if targets.is_empty() {
            break;
        }
        // f_local -> its targets' indices (a value helper and the variant
        // for its calls without a result sit side by side), so we can
        // recognise each target's declaration statement during the scan and
        // only activate it for code in its scope.
        let mut decl_map: FxHashMap<RcLocal, std::ops::Range<usize>> = FxHashMap::default();
        for (idx, t) in targets.iter().enumerate() {
            decl_map.entry(t.f_local.clone()).and_modify(|range| range.end = idx + 1).or_insert(idx..idx + 1);
        }
        // An evidence round tries its targets afresh at every position.
        let rescan = rescan.take().filter(|_| matches!(evidence_round, EvidenceRound::Off));
        let mut newly = Progress {
            revisit: previous.as_ref().map(|previous| previous.bodies.clone()).unwrap_or_default(),
            rescan,
            evidence: evidence_round.clone(),
            evidence_nested: evidence_nested.clone(),
            lines: lines.clone(),
            orphan_twins: orphan_twins.clone(),
            ..Progress::default()
        };
        for (index, target) in targets.iter().enumerate() {
            if let Some(scope) = target.orphan {
                newly.orphan_scopes.entry(scope).or_default().push(index);
            }
        }
        let chunk_orphans_active = newly.orphan_scopes.get(&None).cloned().unwrap_or_default();
        {
            let _span = crate::telemetry::Span::new("D_SCAN");
            let _round = crate::telemetry::Span::new(match (&evidence_round, assign_phase) {
                (EvidenceRound::Probe, _) => "D_SCAN_PROBE",
                (EvidenceRound::Admit(_), _) => "D_SCAN_ADMIT",
                (EvidenceRound::Off, true) => "D_SCAN_ASSIGN",
                (EvidenceRound::Off, false) => "D_SCAN_PLAIN",
            });
            deinline_block(
                &mut body.0,
                &targets,
                &decl_map,
                &chunk_orphans_active,
                &[],
                &Enclosing::function(&[]),
                None,
                true,
                true,
                false,
                &mut newly,
            );
            scan_orphan_bodies(chunk_orphans, &targets, &decl_map, &chunk_orphans_active, &mut newly);
            crate::telemetry::count("converted_binders", newly.binders.len() as u64);
        }
        // Fixed point is reached when an iteration rewrites NOTHING. `newly` gains a
        // binder on EVERY splice (`deinline_block` -> `newly.insert(hit.f_local)`),
        // so `newly.is_empty()` ⟺ zero sites rewritten this iteration ⟺ the AST is
        // stable. Terminate on that alone.
        //
        // The previous extra guard — `break` when `converted.len()` did not grow —
        // was UNSOUND as a termination test: `converted` is a SET of binders, so an
        // iteration that productively rewrites further sites of an ALREADY-converted
        // binder `f` (the chained / nested case: an inner de-inline in a prior
        // iteration exposed a fresh `f`-shaped region) mutates the AST yet leaves
        // `converted.len()` unchanged, stopping the loop one iteration too early and
        // silently leaving those regions un-reconstructed. Termination still holds
        // without it: every splice replaces an inlined region with a literal
        // `f(args)` call, which is never itself a re-matchable inline site — a bare
        // call to a `Local` callee with `Local`/literal args scores 0 anchors
        // (`anchors_in_rvalue`), below the `anchors_in_block(&pat) < 2` collection
        // floor, so it can never be re-collected as a target body. Thus the count of
        // matchable inlined regions strictly decreases each productive iteration and
        // is bounded by the initial AST size. A helper below the floor (E1) matches
        // only in evidence rounds, never a window that is nothing but a rebuilt call
        // (a wrapper's copy is a call written as such), so each of its splices takes
        // in code outside rebuilt calls too; and an evidence round that rewrites
        // nothing ends the loop.
        entering_assign_phase = false;
        match std::mem::take(&mut evidence_round) {
            // The probe counted the evidence targets' matches; the pairs
            // whose counts agree are rebuilt on the same tree next.
            EvidenceRound::Probe if newly.binders.is_empty() => {
                let admitted = admitted_pairs(&newly);
                if admitted.is_empty() {
                    let pending = match (&evidence_nested, &lines) {
                        (None, Some(lines)) => nested_pending(body, lines, &targets),
                        _ => FxHashSet::default(),
                    };
                    if !pending.is_empty() {
                        evidence_nested = Some(std::rc::Rc::new(pending));
                        evidence_round = EvidenceRound::Probe;
                        unchanged_targets = Some(targets);
                        previous = Some(newly);
                        continue;
                    }
                    break;
                }
                evidence_round = EvidenceRound::Admit(std::rc::Rc::new(admitted));
                unchanged_targets = Some(targets);
                previous = Some(newly);
                continue;
            }
            EvidenceRound::Admit(_) if newly.binders.is_empty() => break,
            _ => {}
        }
        if newly.binders.is_empty() {
            if !assign_phase && targets.iter().any(|target| !target.evidence && (target.kind == TKind::Value || target.late())) {
                assign_phase = true;
                entering_assign_phase = true;
                unchanged_targets = Some(targets);
                previous = Some(newly);
                continue;
            }
            // Every other target is stable: the literals line info shows to
            // be whole copies of pure helpers become their calls, which the
            // targets reading those helpers may then match.
            if !constant_copies_done && let Some(lines) = &lines {
                constant_copies_done = true;
                let rebuilt = {
                    let _span = crate::telemetry::Span::new("D_CONSTANT_COPIES");
                    constant_copies::rebuild(body, &lines.copies, &write_counts)
                };
                if !rebuilt.binders.is_empty() {
                    current_captures = None;
                    converted.extend(rebuilt.binders.iter().cloned());
                    helper_cache.forget_rewritten(&rebuilt.bodies);
                    last_targets = Some(targets);
                    newly.binders = rebuilt.binders;
                    newly.bodies = rebuilt.bodies;
                    previous = Some(newly);
                    continue;
                }
            }
            // Every other target is stable: the helpers below the floor
            // get their evidence rounds.
            if lines.is_some() && targets.iter().any(|target| target.evidence) && !evidence_search.exhausted() {
                evidence_round = EvidenceRound::Probe;
                unchanged_targets = Some(targets);
                previous = Some(newly);
                continue;
            }
            break;
        }
        current_captures = None;
        converted.extend(newly.binders.iter().cloned());
        helper_cache.forget_rewritten(&newly.bodies);
        last_targets = Some(targets);
        previous = Some(newly);
        if search.exhausted() { break; }
    }
    if search.exhausted() {
        crate::reconstruction_stats::refuse_site("search_budget_exhausted");
    }
    let materialized = !orphans.is_empty() && materialize_orphans(body, chunk_orphans, &orphans, &converted);
    if !unfolded.is_empty() {
        refold_entry_stores(&mut body.0, &unfolded);
    }
    if !converted.is_empty() {
        {
            let _t = dprof::T::new(&dprof::COLLAPSE_US);
            let _span = crate::telemetry::Span::new("D_COLLAPSE_RESULTS");
            // The collapse reads the final tree's registers and stable values.
            let captures = current_captures
                .unwrap_or_else(|| std::rc::Rc::new(census(body)));
            let facts = Collapse { single_valued: &single_valued, captures: &captures, function: None };
            collapse_value_results(&mut body.0, &facts, &FxHashSet::default());
        }
    }
    dprof::dump();
    materialized
}

// ===================================================================
// Readability: collapse a single-use value de-inline
//   local v = f(args)   (a rebuilt call)
//   if v then BODY end  -- v used exactly once, as the whole condition
// into
//   if f(args) then BODY end
// matching the original source. Only when `v` is read exactly once (in the
// immediately-following statement, anywhere incl. closures) so single-evaluation
// and ordering are preserved.
// ===================================================================

/// A statement that `canon_top` drops: an `Empty` placeholder, a runtime no-op
/// that does not occupy a logical position in a candidate window. MUST stay in
/// lock-step with the filter in `canon_top`: the candidate generator decides
/// which raw index is the K-th *effective* statement, and canon decides what
/// the unifier actually sees, so the two must agree on what counts as a no-op.
/// A comment is NOT trivia (it refuses the body via `body_unsafe`).
fn is_match_trivia(s: &Statement) -> bool {
    matches!(s, Statement::Empty(_))
}

/// `rest` (the statements following some statement) is exactly one unconditional
/// void `return`, ignoring trivia — so control never continues past it and the
/// statement before it sits in tail-control position (see `deinline_block`).
/// For each statement, whether the ones after it are a lone void `return`,
/// trivia aside: one backward pass.
fn void_return_tails(stmts: &[Statement]) -> Vec<bool> {
    #[derive(Clone, Copy, PartialEq)]
    enum Suffix {
        Nothing,
        VoidReturn,
        Other,
    }
    let mut tails = vec![false; stmts.len()];
    let mut after = Suffix::Nothing;
    for (j, statement) in stmts.iter().enumerate().rev() {
        tails[j] = after == Suffix::VoidReturn;
        after = match (statement, after) {
            (statement, after) if is_match_trivia(statement) => after,
            (Statement::Return(ret), Suffix::Nothing) if ret.values.is_empty() => Suffix::VoidReturn,
            _ => Suffix::Other,
        };
    }
    tails
}

/// `void_return_tails` for one suffix, scanning it whole.
#[cfg(test)]
fn continues_with_void_return_only(rest: &[Statement]) -> bool {
    let mut seen = false;
    for s in rest {
        if is_match_trivia(s) {
            continue;
        }
        match s {
            Statement::Return(r) if r.values.is_empty() && !seen => seen = true,
            _ => return false,
        }
    }
    seen
}

/// Upper bound on the EFFECTIVE statement count of a call-site window that can
/// canonicalise to `stmts` (the window ceiling for `match_void`). Inlining lowers a
/// callee's tail `if c then X else Y end` into guard form at the site —
/// `if not c then Y; return end; X` (or the mirror) — so the site's TOP-LEVEL
/// statement count exceeds the pattern's by up to the size of the arms that were
/// lifted out, recursively along the tail spine (the arms' own tail `if`s lift
/// too). A trailing void `return` is skipped when locating the spine `if` (it is
/// the N1 no-op); the caller adds one for a site-only trailing `return`. This only
/// widens the scan for patterns whose spine ends in an `if`; every width is still
/// gated by the exact `canon_top_len == kc` check, so a wider ceiling can only
/// admit windows the old flat `pat_raw_len + 1` bound wrongly cut short.
fn tail_spine_len(stmts: &[Statement]) -> usize {
    let n = stmts.len();
    let last = stmts
        .iter()
        .rev()
        .find(|s| !is_match_trivia(s) && !matches!(s, Statement::Return(r) if r.values.is_empty()));
    match last {
        Some(Statement::If(f)) => {
            n + tail_spine_len(&f.then_block.lock().0) + tail_spine_len(&f.else_block.lock().0)
        }
        _ => n,
    }
}

/// Absolute index of the `n`-th (0-based) NON-trivia statement at/after `from`
/// in `stmts`, or `None` if fewer than `n+1` effective statements remain.
///
/// Used by the Value-prefix matchers (P1/P6) to locate the interposed init-less
/// `local RESULT` declaration: the structurer can leave an `Empty` between the
/// callee-prefix statement(s) and that decl, so the fixed offset
/// `i + prefix_len` would point at it and `result_decl` would bail —
/// silently killing chained / nested AtPrefix reconstruction. Counting only
/// effective statements restores the match; the trivia is later removed by the
/// splice (which spans the absolute window `i..i+consume`).
fn nth_effective_index(stmts: &[Statement], from: usize, n: usize) -> Option<usize> {
    stmts
        .iter()
        .enumerate()
        .skip(from)
        .filter(|(_, s)| !is_match_trivia(s))
        .nth(n)
        .map(|(idx, _)| idx)
}

/// The raw window width at/after `from` that spans up to `max_eff` EFFECTIVE
/// (non-trivia) statements — the trivia-aware analogue of a flat `from + max_eff`
/// ceiling. Interposed `Empty`s do NOT consume the budget, so a window whose
/// *effective* length already equals the pattern is never cut short by the raw
/// ceiling (DeinlineReportNew §2 / F2). The
/// per-width matcher loops still gate each width by `canon_top_len == kc`, so the
/// only effect of a wider ceiling is to KEEP trying widths that the old raw bound
/// `pat_raw_len + 1` wrongly excluded once two or more trivia were interposed.
///
/// Returns the number of raw statements from `from` up to and INCLUDING the
/// `max_eff`-th effective statement, or all remaining statements when fewer than
/// `max_eff` effective statements remain. With no interposed trivia this equals
/// `min(stmts.len() - from, max_eff)` exactly — i.e. byte-identical to the old
/// ceiling in the common case, so non-nested corpus output cannot move.
fn raw_width_for_effective(stmts: &[Statement], from: usize, max_eff: usize) -> usize {
    // Defensive: every caller passes `pat_raw_len + 1 >= 1`, so this never fires in
    // practice (and a `kc..=0` width range would be empty anyway), but it keeps the
    // helper total for any future caller.
    if max_eff == 0 {
        return 0;
    }
    let mut eff = 0usize;
    for (off, s) in stmts[from..].iter().enumerate() {
        if !is_match_trivia(s) {
            eff += 1;
            if eff == max_eff {
                return off + 1;
            }
        }
    }
    stmts.len() - from
}

/// What the collapse knows where it runs: the helpers whose calls give one
/// value, and, for a store's address, the registers of the function the block
/// belongs to (`None`: the chunk) and the reads no call can change.
struct Collapse<'a> {
    single_valued: &'a FxHashSet<RcLocal>,
    captures: &'a crate::deinline_safety::CaptureSafety,
    function: Option<usize>,
}

impl Collapse<'_> {
    /// An address operand of `t[k] = f(args)` that reads the same whether
    /// evaluated before or after the call: a constant; a register of this
    /// function, which SETTABLE reads when it runs, after the call, as the
    /// store after `local v = f(args)` does; or a read no call can change.
    fn stable_address(&self, address: &RValue) -> bool {
        match address {
            RValue::Literal(_) => true,
            RValue::Local(local) if self.captures.register_of(local, self.function) => true,
            _ => self.captures.unchanged_by_calls(address),
        }
    }
}

/// `live_out`: locals of `stmts` read after them (a `repeat` body's, by its
/// `until` condition).
fn collapse_value_results(stmts: &mut Vec<Statement>, facts: &Collapse, live_out: &FxHashSet<RcLocal>) {
    // recurse into nested blocks and closure bodies first.
    let none = FxHashSet::default();
    for s in stmts.iter_mut() {
        match s {
            Statement::If(f) => {
                collapse_value_results(&mut f.then_block.lock().0, facts, &none);
                collapse_value_results(&mut f.else_block.lock().0, facts, &none);
            }
            Statement::While(w) => collapse_value_results(&mut w.block.lock().0, facts, &none),
            Statement::Repeat(r) => {
                let reads = condition_reads(&r.condition);
                collapse_value_results(&mut r.block.lock().0, facts, &reads);
            }
            Statement::NumericFor(nf) => collapse_value_results(&mut nf.block.lock().0, facts, &none),
            Statement::GenericFor(gf) => collapse_value_results(&mut gf.block.lock().0, facts, &none),
            _ => {}
        }
        visit_stmt_rvalues_mut(s, &mut |rv| {
            collapse_in_closures(rv, facts);
            true
        });
    }

    let taken = std::mem::take(stmts);
    let n = taken.len();
    // One linear pass recording, per local, the greatest top-level index that reads
    // / writes it (recursing into nested blocks + closures via `collect_reads` /
    // `collect_written`, the exact mirrors of `count_local_reads` and the old
    // per-tail write scan). This replaces the per-triple full-tail rescans
    // (`count_local_reads(&taken[i+3..])` and a `collect_written(&taken[i+2..])`
    // membership test), turning the dense-block Θ(N²) into Θ(N): "v not read
    // at/after j" ⟺ `last_read[v]` is absent or `< j`. (The bounded `== 1`
    // read-count below stays an exact scan — a max-index cannot express "exactly
    // one".)
    let mut last_read: FxHashMap<RcLocal, usize> = FxHashMap::default();
    let mut last_write: FxHashMap<RcLocal, usize> = FxHashMap::default();
    // Reuse the two scratch sets across statements (drain, don't reallocate),
    // mirroring `build_last_occ`. `k` ascends, and within a statement every drained
    // local is stored with the same `k`, so drain order is irrelevant.
    let mut rd: FxHashSet<RcLocal> = FxHashSet::default();
    let mut wr: FxHashSet<RcLocal> = FxHashSet::default();
    for (k, s) in taken.iter().enumerate() {
        collect_reads(std::slice::from_ref(s), &mut rd);
        for v in rd.drain() {
            last_read.insert(v, k);
        }
        collect_written(std::slice::from_ref(s), &mut wr);
        for v in wr.drain() {
            last_write.insert(v, k);
        }
    }
    // From the end, so that a value moved into the statement after it lets
    // the one before move in as well (`local a = f(); local b = g(); h(a,
    // b)` is `h(f(), g())`). `kept` holds the statements kept so far, last
    // first, each with the last original statement it covers.
    let mut kept: Vec<(Statement, usize)> = Vec::with_capacity(n);
    // A literal's declaration between the call and its use runs nothing the
    // call could see or change (`local v2 = f(x); local v3 = nil; g(v2, v3)`).
    let inert = |statement: &Statement| is_match_trivia(statement) || matches!(statement, Statement::Assign(a)
        if a.prefix && !a.parallel && a.left.len() == 1 && matches!(a.right.as_slice(), [RValue::Literal(_)]));
    for (i, statement) in taken.into_iter().enumerate().rev() {
        let at = kept.iter().rposition(|(kept, _)| !inert(kept));
        if let Some(at) = at
            && let Some((next, covers)) = kept.get(at)
            && let Statement::Assign(a) = &statement
            && let Some((v, call)) = value_call_decl(a)
            && count_local_reads(std::slice::from_ref(next), &v) == 1
            && last_read.get(&v).is_none_or(|k| k <= covers)
            && !live_out.contains(&v)
            // `v`'s declaration is about to be removed, so `v` must not be
            // *written* anywhere we keep either — a later `v = ...` (e.g. inside
            // the collapsed `if`) would otherwise be left with no declaration.
            && last_write.get(&v).is_none_or(|&k| k < i + 1)
            && let Some(collapsed) = collapse_use(next, &v, call, facts)
        {
            // The rebuilt call now lives inside `collapsed`, still carrying
            // its `rebuilt` attribute for the formatter's site comment.
            kept[at] = (collapsed, *covers);
        } else {
            kept.push((statement, i));
        }
    }
    *stmts = kept.into_iter().rev().map(|(statement, _)| statement).collect();
}

/// `local v = <rebuilt Call>` -> (v, the call rvalue); also `local v = P
/// or f(args)` ([`match_short_circuit`]), one value whatever `f` returns.
fn value_call_decl(a: &Assign) -> Option<(RcLocal, &RValue)> {
    let rebuilt = |value: &RValue| matches!(value, RValue::Call(c) if c.rebuilt.is_some());
    if a.prefix && !a.parallel && a.left.len() == 1 && a.right.len() == 1 {
        if let LValue::Local(v) = &a.left[0]
            && (rebuilt(&a.right[0])
                || matches!(&a.right[0], RValue::Binary(binary)
                    if binary.operation == BinaryOperation::Or && rebuilt(&binary.right)))
        {
            return Some((v.clone(), &a.right[0]));
        }
    }
    None
}

/// If `s` uses `v` exactly in a leading, order-safe position (the whole `if`
/// condition `v`/`not v`, the whole `return v`, or the whole assign RHS `= v`),
/// returns `s` with `v` replaced by `call`. Otherwise `None`.
///
/// `single_valued` holds the binders of helpers proven to return exactly one
/// value. Any other call is refused the MULTI-VALUE-context arms — `return v`
/// -> `return f(args)` (a tail call spreads all values, or none) and a
/// MULTI-LHS `a, b = v` -> `a, b = f(args)` would expose values the original
/// single-LHS `local v = f(args)` had truncated away. Single-value contexts (an
/// `if` condition, a SINGLE-LHS assign) truncate to one value either way and stay
/// sound for every helper. `stable_address` tells the address operands a store
/// may evaluate before the call (`lvalue_safe_for_collapse`).
fn collapse_use(s: &Statement, v: &RcLocal, call: &RValue, facts: &Collapse) -> Option<Statement> {
    let stable_address = |address: &RValue| facts.stable_address(address);
    let is_v = |rv: &RValue| matches!(rv, RValue::Local(x) if x == v);
    let is_not_v = |rv: &RValue| {
        matches!(rv, RValue::Unary(u)
            if u.operation == UnaryOperation::Not && is_v(&u.value))
    };
    // Only a call proven to return one value may move into a multi-value
    // context; any other value is one.
    let exactly_one = !is_multiple(call) || call_callee_local(call).is_some_and(|l| facts.single_valued.contains(l));
    let specific = match s {
        Statement::If(f) if is_v(&f.condition) || is_not_v(&f.condition) => {
            let cond = if is_v(&f.condition) {
                call.clone()
            } else {
                RValue::Unary(Unary {
                    node_origin: Default::default(),
                    value: Box::new(call.clone()),
                    operation: UnaryOperation::Not,
                })
            };
            Some(Statement::If(If {
                node_origin: Default::default(),
                condition: cond,
                then_block: f.then_block.clone(),
                else_block: f.else_block.clone(),
            }))
        }
        // `return v` is a MULTI-VALUE (tail) context: `return f(args)` would
        // propagate ALL of a multi-value helper's values, where `local v = f(args)`
        // truncated to one. Refuse the collapse for such a helper (keep the sound
        // `local v = f(args); return v`); scalar helpers collapse as before.
        Statement::Return(r)
            if r.values.len() == 1 && is_v(&r.values[0]) && exactly_one =>
        {
            Some(Statement::Return(Return {
                node_origin: Default::default(),
                values: vec![call.clone()],
            }))
        }
        // A bare `Local`/`Global` target is always safe; an INDEXED target
        // (`t[k]`, `t.field`) only when its address reads the same before and
        // after the moved-in call (see `lvalue_safe_for_collapse`), and only as
        // the single target of the store.
        // A SINGLE-LHS `x = v` truncates the call to one value either way (sound for
        // any helper); a MULTI-LHS `a, b = v` is a multi-value context, so refuse it
        // for a multi-value helper (it would bind b/... to values the original
        // single-LHS `local v = f(args)` truncated away).
        Statement::Assign(a)
            if a.right.len() == 1
                && is_v(&a.right[0])
                && !a.compound
                && a.left.iter().all(|left| lvalue_safe_for_collapse(left, &stable_address))
                && (a.left.len() == 1 || (exactly_one && a.left.iter().all(|left| !matches!(left, LValue::Index(_))))) =>
        {
            Some(Statement::Assign(Assign {
                node_origin: Default::default(),
                left: a.left.clone(),
                right: vec![call.clone()],
                prefix: a.prefix,
                parallel: a.parallel,
                compound: false,
            }))
        }
        _ => None,
    };
    specific.or_else(|| collapse_into_leading_value(s, v, call, exactly_one, facts))
}

/// The value placed where `s` reads `v` first of all it evaluates, after
/// only reads (`assert(v, msg)` -> `assert(isCallable(x), msg)`, a host's
/// leading value as [`visit_leading_values`] finds it): it runs there
/// rather than before `s`, so none of those reads may see a change, a
/// local no call can change or an unchanging import. Where all of a value's
/// results are taken, only one value may move in.
fn collapse_into_leading_value(s: &Statement, v: &RcLocal, value: &RValue, exactly_one: bool, facts: &Collapse) -> Option<Statement> {
    // A local the source declared stays declared.
    if v.preserve_binding() {
        return None;
    }
    let register = |local: &RcLocal| facts.captures.register_of(local, facts.function);
    let unchanged = |read: &Earlier| {
        let Earlier::Value(read) = read;
        facts.captures.stable_at(read, facts.function) || facts.captures.unchanged_by_calls(read)
    };
    let mut host = s.clone();
    let mut placed = false;
    visit_leading_values(&mut host, &register, &mut |slot, evaluated_before, spread| {
        if !matches!(slot, RValue::Local(read) if read == v) {
            return false;
        }
        if (spread == Spread::One || exactly_one) && evaluated_before.iter().all(unchanged) {
            *slot = value.clone();
            placed = true;
        }
        // `v` is read once: this read decides.
        true
    });
    placed.then(|| {
        crate::telemetry::count("collapse_into_leading_value", 1);
        select_prefix_calls(&mut host);
        host
    })
}

/// A collapse-safe assignment target: a bare name binding (`x` / `GLOBAL`) whose
/// only effect is the store of the RHS value, or an INDEXED target (`t[k]`,
/// `t.f`, the Store result mode) whose address reads the same before and after
/// the call. Luau evaluates an address operand that is not a register of the
/// function before the RHS (`compileLValue`), so `t[k] = f()` would read it
/// where `local v = f(); t[k] = v` reads it after the call: exact only for a
/// constant, a register (SETTABLE reads it when it runs, after the call, in
/// both) or a value no call can change.
fn lvalue_safe_for_collapse(l: &LValue, stable_address: &dyn Fn(&RValue) -> bool) -> bool {
    match l {
        LValue::Local(_) | LValue::Global(_) => true,
        LValue::Index(index) => stable_address(&index.left) && stable_address(&index.right),
    }
}

/// The single local a reconstructed `helper(args)` call targets (`f` in
/// `f(args)`), if the callee is a bare local — used to look the callee up in the
/// multi-value-helper set during collapse.
fn call_callee_local(call: &RValue) -> Option<&RcLocal> {
    if let RValue::Call(c) = call {
        if let RValue::Local(l) = c.value.as_ref() {
            return Some(l);
        }
    }
    None
}

/// Does any `return <expr>` in `stmts` (recursing into nested control-flow blocks
/// but NOT into nested closures — their returns are not this function's) return a
/// single NON-scalar value (a call / method-call / vararg / select)? Such a helper
/// can yield MORE than one value when tail-called.
///
/// P7-A introduced Value targets with a call/method leaf (`return process(x)`),
/// reconstructed soundly as the single-LHS, truncated `local RESULT = helper(args)`.
/// But the cosmetic `collapse_value_results` pass would then spread that helper's
/// values into a MULTI-VALUE context — `return RESULT` -> `return helper(args)` (a
/// tail call propagates ALL values) or `a, b = RESULT` -> `a, b = helper(args)` —
/// where the original truncated to exactly one. Pre-P7-A every Value helper was
/// scalar (1-value), so the collapse was always sound; flagging call-return helpers
/// here lets `collapse_use` refuse exactly the multi-value-context arms for them.
/// Whether every call of a function with this body returns exactly one
/// value: each `return` lists one value that is not a call's or `...`'s
/// results, and no path runs off the end of the body.
pub(crate) fn returns_exactly_one(body: &[Statement]) -> bool {
    fn one_value_returns(stmts: &[Statement]) -> bool {
        stmts.iter().all(|statement| match statement {
            Statement::Return(ret) => {
                matches!(ret.values.as_slice(), [value]
                    if !matches!(value, RValue::Call(_) | RValue::MethodCall(_) | RValue::VarArg(_)))
            }
            Statement::If(f) => one_value_returns(&f.then_block.lock().0) && one_value_returns(&f.else_block.lock().0),
            Statement::While(w) => one_value_returns(&w.block.lock().0),
            Statement::Repeat(r) => one_value_returns(&r.block.lock().0),
            Statement::NumericFor(nf) => one_value_returns(&nf.block.lock().0),
            Statement::GenericFor(gf) => one_value_returns(&gf.block.lock().0),
            _ => true,
        })
    }
    fn always_returns(stmts: &[Statement]) -> bool {
        match stmts.iter().rev().find(|statement| !is_match_trivia(statement)) {
            Some(Statement::Return(_)) => true,
            Some(Statement::If(f)) => always_returns(&f.then_block.lock().0) && always_returns(&f.else_block.lock().0),
            // A loop nothing but a `return` leaves never runs past its end.
            Some(Statement::While(w)) => matches!(w.condition, RValue::Literal(Literal::Boolean(true)))
                && !has_owned_break(&w.block.lock().0),
            Some(Statement::Repeat(r)) => matches!(r.condition, RValue::Literal(Literal::Boolean(false)))
                && !has_owned_break(&r.block.lock().0),
            _ => false,
        }
    }
    one_value_returns(body) && always_returns(body)
}

pub(crate) fn count_local_reads(stmts: &[Statement], v: &RcLocal) -> usize {
    stmts
        .iter()
        .map(|s| {
            let mut n = s.values_read().iter().filter(|r| **r == v).count();
            match s {
                Statement::If(f) => {
                    n += count_local_reads(&f.then_block.lock().0, v);
                    n += count_local_reads(&f.else_block.lock().0, v);
                }
                Statement::While(w) => n += count_local_reads(&w.block.lock().0, v),
                Statement::Repeat(r) => n += count_local_reads(&r.block.lock().0, v),
                Statement::NumericFor(nf) => n += count_local_reads(&nf.block.lock().0, v),
                Statement::GenericFor(gf) => n += count_local_reads(&gf.block.lock().0, v),
                _ => {}
            }
            visit_stmt_rvalues(s, &mut |rv| {
                n += rvalue_closure_reads(rv, v);
                true
            });
            n
        })
        .sum()
}

/// Reads of `v` captured inside closure bodies within `rv` (the non-closure reads
/// are already counted via `values_read`).
fn rvalue_closure_reads(rv: &RValue, v: &RcLocal) -> usize {
    match rv {
        RValue::Closure(c) => count_local_reads(&c.function.0.lock().body.0, v),
        RValue::Call(c) => {
            rvalue_closure_reads(&c.value, v)
                + c.arguments
                    .iter()
                    .map(|a| rvalue_closure_reads(a, v))
                    .sum::<usize>()
        }
        RValue::MethodCall(m) => {
            rvalue_closure_reads(&m.value, v)
                + m.arguments
                    .iter()
                    .map(|a| rvalue_closure_reads(a, v))
                    .sum::<usize>()
        }
        RValue::Index(ix) => rvalue_closure_reads(&ix.left, v) + rvalue_closure_reads(&ix.right, v),
        RValue::Unary(u) => rvalue_closure_reads(&u.value, v),
        RValue::Binary(b) => rvalue_closure_reads(&b.left, v) + rvalue_closure_reads(&b.right, v),
        RValue::Table(t) => t
            .0
            .iter()
            .map(|(k, val)| {
                k.as_ref().map_or(0, |k| rvalue_closure_reads(k, v)) + rvalue_closure_reads(val, v)
            })
            .sum(),
        RValue::Select(Select::Call(c)) => {
            rvalue_closure_reads(&c.value, v)
                + c.arguments
                    .iter()
                    .map(|a| rvalue_closure_reads(a, v))
                    .sum::<usize>()
        }
        RValue::Select(Select::MethodCall(m)) => {
            rvalue_closure_reads(&m.value, v)
                + m.arguments
                    .iter()
                    .map(|a| rvalue_closure_reads(a, v))
                    .sum::<usize>()
        }
        RValue::IfExpression(e) => {
            rvalue_closure_reads(&e.condition, v)
                + rvalue_closure_reads(&e.then_value, v)
                + rvalue_closure_reads(&e.else_value, v)
        }
        _ => 0,
    }
}

// ---- Tail-liveness index --------------------------------------------------
//
// `any_local_live(&stmts[X..], set)` asks: does any local in `set` occur (read
// OR write, recursively into nested blocks AND closure bodies) at some top-level
// index >= X? That is exactly `∃ v ∈ set : last_occ[v] >= X`, where `last_occ[v]`
// is the greatest top-level index of `stmts` whose recursive contents read-or-
// write `v`:
//   any_local_live(&stmts[X..], set)
//     = ∃ v∈set : count_local_reads(&stmts[X..], v) > 0 ∨ v ∈ collect_written(&stmts[X..])
//     = ∃ v∈set : ∃ k>=X : v ∈ (reads(stmts[k]) ∪ written(stmts[k]))
//     = ∃ v∈set : last_occ[v] >= X.
// The driver (`deinline_block` step 2) scans O(N) positions and previously
// rescanned the whole tail at every position — O(N²), the #1 serial-tail cost.
// Computing `last_occ` once (and rebuilding only the cursor suffix on the rare
// accept) makes each query O(|set|).

/// Insert every local READ within `stmts` (recursively into nested blocks and
/// closure bodies). Mirrors `count_local_reads`/`rvalue_closure_reads` exactly
/// (set-presence ⟺ count > 0), but enumerates all read locals instead of
/// counting one.
pub(crate) fn collect_reads(stmts: &[Statement], out: &mut FxHashSet<RcLocal>) {
    for s in stmts {
        s.visit_local_reads(&mut |r| {
            out.insert(r.clone());
            true
        });
        match s {
            Statement::If(f) => {
                collect_reads(&f.then_block.lock().0, out);
                collect_reads(&f.else_block.lock().0, out);
            }
            Statement::While(w) => collect_reads(&w.block.lock().0, out),
            Statement::Repeat(r) => collect_reads(&r.block.lock().0, out),
            Statement::NumericFor(nf) => collect_reads(&nf.block.lock().0, out),
            Statement::GenericFor(gf) => collect_reads(&gf.block.lock().0, out),
            _ => {}
        }
        visit_stmt_rvalues(s, &mut |rv| {
            collect_reads_in_closures(rv, out);
            true
        });
    }
}

/// Reads of locals captured inside closure bodies within `rv`. Structural mirror
/// of `rvalue_closure_reads`.
fn collect_reads_in_closures(rv: &RValue, out: &mut FxHashSet<RcLocal>) {
    match rv {
        RValue::Closure(c) => collect_reads(&c.function.0.lock().body.0, out),
        RValue::Call(c) => {
            collect_reads_in_closures(&c.value, out);
            for a in &c.arguments {
                collect_reads_in_closures(a, out);
            }
        }
        RValue::MethodCall(m) => {
            collect_reads_in_closures(&m.value, out);
            for a in &m.arguments {
                collect_reads_in_closures(a, out);
            }
        }
        RValue::Index(ix) => {
            collect_reads_in_closures(&ix.left, out);
            collect_reads_in_closures(&ix.right, out);
        }
        RValue::Unary(u) => collect_reads_in_closures(&u.value, out),
        RValue::Binary(b) => {
            collect_reads_in_closures(&b.left, out);
            collect_reads_in_closures(&b.right, out);
        }
        RValue::Table(t) => {
            for (k, val) in &t.0 {
                if let Some(k) = k {
                    collect_reads_in_closures(k, out);
                }
                collect_reads_in_closures(val, out);
            }
        }
        RValue::Select(Select::Call(c)) => {
            collect_reads_in_closures(&c.value, out);
            for a in &c.arguments {
                collect_reads_in_closures(a, out);
            }
        }
        RValue::Select(Select::MethodCall(m)) => {
            collect_reads_in_closures(&m.value, out);
            for a in &m.arguments {
                collect_reads_in_closures(a, out);
            }
        }
        RValue::IfExpression(e) => {
            collect_reads_in_closures(&e.condition, out);
            collect_reads_in_closures(&e.then_value, out);
            collect_reads_in_closures(&e.else_value, out);
        }
        _ => {}
    }
}

/// The locals a `repeat` condition reads, which its body's locals may be.
fn condition_reads(condition: &RValue) -> FxHashSet<RcLocal> {
    let mut reads = FxHashSet::default();
    collect_reads(&[Statement::Return(Return::new(vec![condition.clone()]))], &mut reads);
    reads
}

/// Where a block sits in its function, for the locals read after it: a
/// site's own locals must be dead once it is a call, also beyond the block
/// (a written parameter stands for a local declared anywhere before the
/// site, [`absorb_arguments`]). Each block holding another lends it the
/// statements around the one holding it; nothing is collected until a site
/// asks ([`Liveness::live_after_block`]).
#[derive(Clone, Copy, Default)]
struct Enclosing<'a> {
    /// The parent block's statements before the one holding this block:
    /// their top-level declarations are in scope here.
    before: &'a [Statement],
    /// The parent block's statements after it: they run after this block.
    after: &'a [Statement],
    /// The loop variables the statement holding this block declares for it,
    /// bound anew on every trip.
    vars: &'a [RcLocal],
    /// The block runs again when it ends (a loop body): a local declared
    /// outside it is read by the next trip (taken as read, as every local
    /// a site binds outside its window is).
    looping: bool,
    /// A `repeat` body's `until` condition, which reads the body's locals.
    until: Option<&'a RValue>,
    /// The parent block's own; `None` for a function's body.
    parent: Option<&'a Enclosing<'a>>,
    /// A function body's parameters.
    params: &'a [RcLocal],
    /// The condition of the `if` this block is the `then` arm of.
    guard: Option<&'a RValue>,
}

impl<'a> Enclosing<'a> {
    /// A function's body.
    fn function(params: &'a [RcLocal]) -> Self {
        Self { params, ..Self::default() }
    }

    /// A block of the statement between `before` and `after` in the block
    /// `parent` describes.
    fn nested(parent: &'a Enclosing<'a>, before: &'a [Statement], after: &'a [Statement]) -> Self {
        Self { before, after, parent: Some(parent), ..Self::default() }
    }

    /// Each local declared outside the block and in scope in it, with the
    /// depth of the block declaring it (0 for this one, 1 for its parent):
    /// `k` for the loop variables of the `k`-th block up, `k + 1` for the
    /// declarations in its `before`, the function body's depth for its
    /// parameters.
    fn declared_outside(&self) -> FxHashMap<RcLocal, usize> {
        let mut declared = FxHashMap::default();
        let mut node = self;
        let mut depth = 0;
        loop {
            for var in node.vars {
                declared.entry(var.clone()).or_insert(depth);
            }
            for statement in node.before {
                if let Statement::Assign(assign) = statement
                    && assign.prefix
                {
                    for left in &assign.left {
                        if let LValue::Local(local) = left {
                            declared.entry(local.clone()).or_insert(depth + 1);
                        }
                    }
                }
            }
            let Some(parent) = node.parent else {
                for param in node.params {
                    declared.entry(param.clone()).or_insert(depth);
                }
                return declared;
            };
            node = parent;
            depth += 1;
        }
    }

    /// Whether `local`, declared by the block `depth` levels up, is read
    /// after this block: by the statements after a block in between, by the
    /// next trip of a loop in between, or by the declaring block's `until`.
    fn read_after(&self, local: &RcLocal, depth: usize) -> bool {
        let mut node = self;
        for _ in 0..depth {
            if node.looping || block_reads_local(node.after, local) {
                return true;
            }
            let Some(parent) = node.parent else { return false };
            node = parent;
        }
        node.until.is_some_and(|until| reads_local(until, local))
    }
}

/// The tail liveness of a block's locals ([`tail_has_live`]): the index of
/// its own statements, built on first use and dropped by the driver after
/// each splice, and where the block sits.
#[derive(Default)]
struct Liveness<'a> {
    index: Option<FxHashMap<RcLocal, usize>>,
    around: Option<&'a Enclosing<'a>>,
    declared_outside: std::cell::OnceCell<FxHashMap<RcLocal, usize>>,
}

impl<'a> Liveness<'a> {
    fn new(around: &'a Enclosing<'a>) -> Self {
        Self { around: Some(around), ..Self::default() }
    }

    /// Whether `local` is read after the block: one the block declares only
    /// by a `repeat` body's `until`, one declared around it wherever its
    /// scope goes on ([`Enclosing::read_after`]). A local of an enclosing
    /// function is captured, which every rule binding a local declared
    /// outside its window refuses first.
    fn live_after_block(&self, local: &RcLocal) -> bool {
        let Some(around) = self.around else { return false };
        let depth = self.declared_outside.get_or_init(|| around.declared_outside()).get(local).copied().unwrap_or(0);
        around.read_after(local, depth)
    }
}

/// Map each local to the greatest top-level index `k` (in `from..stmts.len()`)
/// whose statement reads-or-writes it. The read half mirrors `count_local_reads`
/// and the write half reuses `collect_written`, so membership is identical to the
/// per-statement predicate `any_local_live` tests. Rebuilt from the cursor on the
/// rare accept; because the cursor only advances, occurrences below `from` are
/// never queried (every future query uses `tail_start >= from`), so dropping them
/// is sound.
fn build_last_occ(stmts: &[Statement], from: usize) -> FxHashMap<RcLocal, usize> {
    let mut last_occ: FxHashMap<RcLocal, usize> = FxHashMap::default();
    let mut occ: FxHashSet<RcLocal> = FxHashSet::default();
    for (k, s) in stmts.iter().enumerate().skip(from) {
        collect_reads(std::slice::from_ref(s), &mut occ);
        collect_written(std::slice::from_ref(s), &mut occ);
        for v in occ.drain() {
            last_occ.insert(v, k); // k ascending ⇒ final stored value is the max
        }
    }
    last_occ
}

/// `any_local_live(&stmts[tail_start..], set)` via the tail-liveness index, built
/// LAZILY on first use and cached in `last_occ` (the original `any_local_live`
/// only ran on a successful unify, so eager per-block construction would do work
/// for the many blocks that have a target in scope but never actually match).
/// The cache is invalidated by the driver whenever it splices, so it is always
/// consistent with the current `stmts`. (Empty `set` ⇒ false, matching
/// `any_local_live`, and without forcing a build.) A local dead in the rest of
/// the block is still live when read after the block
/// ([`Liveness::live_after_block`]).
fn tail_has_live(
    last_occ: &mut Liveness,
    stmts: &[Statement],
    from: usize,
    tail_start: usize,
    set: &FxHashSet<RcLocal>,
) -> bool {
    if set.is_empty() {
        return false;
    }
    // Build the index lazily from the scan cursor `from`. Every query in a block
    // uses `tail_start >= from` (the cursor only advances between accepts, and the
    // first query after each splice establishes `from`), so occurrences below
    // `from` are never inspected — see `build_last_occ`'s doc. Cheaper than from 0.
    let idx = last_occ.index.get_or_insert_with(|| build_last_occ(stmts, from));
    set.iter().any(|v| idx.get(v).is_some_and(|&k| k >= tail_start)) || set.iter().any(|v| last_occ.live_after_block(v))
}

fn collapse_in_closures(rv: &mut RValue, facts: &Collapse) {
    // Find every closure within `rv` and run the collapse inside its body. Descent
    // uses the enum_dispatch `Traverse::rvalues_mut` (exhaustive by construction, so
    // it can never silently drop a new RValue variant — incl. `IfExpression`),
    // mirroring `expr_deinline::write_counts_in_closures`.
    if let RValue::Closure(c) = rv {
        let inner = Collapse { function: Some(Arc::as_ptr(&c.function.0) as usize), ..*facts };
        collapse_value_results(&mut c.function.0.lock().body.0, &inner, &FxHashSet::default());
        return;
    }
    rv.visit_rvalues_mut(&mut |child| {
        collapse_in_closures(child, facts);
        true
    });
}

// ===================================================================
// Canonicalisation (collapse the return ⇄ guard duality)
// ===================================================================

fn negate_canon(cond: RValue) -> RValue {
    match cond {
        RValue::Unary(u) if u.operation == UnaryOperation::Not => *u.value,
        RValue::Binary(b)
            if matches!(
                b.operation,
                BinaryOperation::Equal | BinaryOperation::NotEqual
            ) =>
        {
            let operation = if b.operation == BinaryOperation::Equal {
                BinaryOperation::NotEqual
            } else {
                BinaryOperation::Equal
            };
            RValue::Binary(Binary {
                node_origin: Default::default(),
                left: b.left,
                right: b.right,
                operation,
            })
        }
        other => RValue::Unary(Unary {
            node_origin: Default::default(),
            value: Box::new(other),
            operation: UnaryOperation::Not,
        }),
    }
}

/// P9: EVERY condition has an exact boolean inverse for the §8 guard-polarity
/// flip. The Lua identity `if C then A else B ≡ if not C then B else A` holds for
/// ANY expression C — C is still evaluated exactly once, in the same place, with
/// the same short-circuit behaviour; only the branch order swaps. `negate_canon`
/// realises this inverse losslessly: it strips a leading `not`, swaps `==`/`~=`,
/// and for everything else (relational `< <= > >=`, `and`/`or`, calls, …) simply
/// WRAPS in `not`. That wrap is purely structural — it does NOT push the `not`
/// inward (no De Morgan) and does NOT turn `not (a < b)` into the NaN-unsafe
/// `a >= b`. The pattern side is already in this wrapped form (`unguard` applies
/// `negate_canon` to every guard condition unconditionally), so the wrapped
/// candidate condition unifies with it EXACTLY. Hence the flip is value-exact and
/// NaN-safe for all conditions, and gating it added nothing but missed matches —
/// so it now admits every condition.
fn cond_exact_invertible(_c: &RValue) -> bool {
    true
}

pub(crate) fn canon(stmts: &[Statement]) -> Vec<Statement> {
    canon_tail(stmts, true)
}

/// A canonical window: a run of statements shared with others (the block's
/// canonical statements, or one window built on its own).
#[derive(Clone, Default)]
struct Window {
    statements: std::rc::Rc<Vec<Statement>>,
    range: std::ops::Range<usize>,
}

impl Window {
    fn owned(statements: Vec<Statement>) -> Self {
        let range = 0..statements.len();
        Self { statements: std::rc::Rc::new(statements), range }
    }
}

impl std::ops::Deref for Window {
    type Target = [Statement];

    fn deref(&self) -> &[Statement] {
        &self.statements[self.range.clone()]
    }
}

/// The tail-canon of the contiguous candidate windows of the block being
/// scanned. A window `stmts[start..start + w]` is built once per position,
/// however many targets ask for it (`windows`, cleared at each position).
/// Below that, canon maps each top-level statement on its own unless a guard
/// folds what follows it, and only an `if` takes another form as the last
/// statement. So each statement's canonical form is built once for the
/// whole scan (`middle`, the last `if`s in `last`), and a window of real
/// statements ending in anything else is a run of `middle`, shared rather
/// than copied. The window fuel adds up node counts kept as prefix sums
/// (`nodes`). Only the void attempt-1 path and the value regions use it; the
/// non-contiguous `match_value_prefixed` union and the rewritten windows are
/// built where they are needed. A splice updates what it changes
/// ([`CanonCache::spliced`]).
#[derive(Default)]
struct CanonCache {
    windows: FxHashMap<(usize, usize), Window>,
    middle: Option<std::rc::Rc<Vec<Statement>>>,
    last: Vec<Option<Window>>,
    nodes: Vec<usize>,
    /// Return-mode windows always end at the block's end. They used to be
    /// rebuilt for every target, even at the same position. Their fuel is
    /// still charged for every attempt; these caches only save tree copies.
    returned: Option<Window>,
    returned_shape: Option<Option<usize>>,
    returned_nodes: Option<usize>,
    returned_prefix: Option<Option<std::rc::Rc<(Vec<Statement>, Vec<RValue>)>>>,
    /// Whether the block returns on every path ([`block_always_returns`]),
    /// which every return-mode window, running to its end, needs.
    returns: Option<bool>,
    /// The kinds of the values the statement at this position evaluates
    /// ([`kind_bit`]), which a hosted copy's value must be one of.
    kinds: Option<u32>,
}

impl CanonCache {
    /// A new position: its windows start elsewhere.
    fn clear(&mut self) {
        self.windows.clear();
        self.returned = None;
        self.returned_shape = None;
        self.returned_nodes = None;
        self.returned_prefix = None;
        self.kinds = None;
    }

    /// [`CanonCache::returns`].
    fn returns(&mut self, stmts: &[Statement]) -> bool {
        *self.returns.get_or_insert_with(|| block_always_returns(stmts))
    }

    /// [`CanonCache::kinds`] of `statement`, the one at this position.
    fn kinds(&mut self, statement: &Statement) -> u32 {
        *self.kinds.get_or_insert_with(|| {
            fn walk(value: &RValue, kinds: &mut u32) {
                *kinds |= kind_bit(value);
                value.visit_rvalues(&mut |child| {
                    walk(child, kinds);
                    true
                });
            }
            let mut kinds = 0;
            visit_stmt_rvalues(statement, &mut |value| {
                walk(value, &mut kinds);
                true
            });
            kinds
        })
    }

    /// `stmts[start..start + added]` replaced `removed` statements at
    /// `start`: the canonical forms of the others stay as they are.
    fn spliced(&mut self, stmts: &[Statement], start: usize, removed: usize, added: usize) {
        self.clear();
        match self.middle.as_mut().map(std::rc::Rc::get_mut) {
            Some(Some(middle)) => {
                middle.splice(
                    start..start + removed,
                    stmts[start..start + added].iter().map(|statement| canon_statement(statement.clone(), false)),
                );
            }
            _ => self.middle = None,
        }
        self.last.clear();
        self.nodes.truncate(start + 1);
        self.returns = None;
        self.kinds = None;
    }

    /// Every statement's canonical form as a middle one.
    fn middle(&mut self, stmts: &[Statement]) -> &std::rc::Rc<Vec<Statement>> {
        self.middle.get_or_insert_with(|| {
            std::rc::Rc::new(stmts.iter().map(|statement| canon_statement(statement.clone(), false)).collect())
        })
    }

    fn last(&mut self, stmts: &[Statement], at: usize) -> Window {
        if self.last.is_empty() {
            self.last.resize(stmts.len(), None);
        }
        self.last[at].get_or_insert_with(|| {
            Window::owned(vec![canon_statement(stmts[at].clone(), true)])
        }).clone()
    }

    fn returned(&mut self, stmts: &[Statement], start: usize) -> Window {
        if let Some(window) = &self.returned {
            return window.clone();
        }
        // Return-mode windows may be the first match tried near the end of
        // a large block. Do not initialize `middle` for its unrelated prefix.
        let window = Window::owned(canon_recurse(canon_top(&stmts[start..], true), true));
        self.returned = Some(window.clone());
        window
    }

    fn returned_shape(&mut self, window: &[Statement]) -> Option<usize> {
        *self.returned_shape.get_or_insert_with(|| {
            (!block_has_void_return(window) && !has_depth_zero_loop_control(window, 0))
                .then(|| canon_top_len(window, true))
        })
    }

    fn returned_nodes(&mut self, window: &[Statement]) -> usize {
        *self.returned_nodes.get_or_insert_with(|| window.iter().map(dbg_stmt_node_count).sum())
    }

    fn returned_prefix(&mut self, stmts: &[Statement], start: usize) -> Option<std::rc::Rc<(Vec<Statement>, Vec<RValue>)>> {
        self.returned_prefix.get_or_insert_with(|| returned_before(&stmts[start..]).map(std::rc::Rc::new)).clone()
    }

    /// The node count of `stmts[start..start + w]`, what [`charge_window`]
    /// charges for building it.
    fn nodes(&mut self, stmts: &[Statement], start: usize, w: usize) -> usize {
        if self.nodes.is_empty() {
            self.nodes.push(0);
        }
        while self.nodes.len() <= start + w {
            let total = self.nodes[self.nodes.len() - 1] + dbg_stmt_node_count(&stmts[self.nodes.len() - 1]);
            self.nodes.push(total);
        }
        self.nodes[start + w] - self.nodes[start]
    }

    /// `canon_recurse(canon_top(&stmts[start..start + w], true), true)`. With
    /// no guard folding the rest of the window (`unguard`), that is each
    /// statement's own canonical form, the last one's in tail position.
    fn canonical(&mut self, stmts: &[Statement], start: usize, w: usize) -> Window {
        let mut real: Vec<usize> = (start..start + w).filter(|&k| !is_match_trivia(&stmts[k])).collect();
        // N1: a trailing void return is dropped.
        if real.last().is_some_and(|&k| matches!(&stmts[k], Statement::Return(r) if r.values.is_empty())) {
            real.pop();
        }
        let (Some(&first), Some((&tail, body))) = (real.first(), real.split_last()) else { return Window::default() };
        let distributed = body.last().is_some_and(|&k| {
            matches!(&stmts[k], Statement::If(f) if distributes_return(f, std::slice::from_ref(&stmts[tail])))
        });
        if distributed || body.iter().any(|&k| is_foldable_guard(&stmts[k])) {
            return Window::owned(canon_recurse(canon_top(&stmts[start..start + w], true), true));
        }
        // A single statement needs only its tail form. Building `middle`
        // here used to canonicalize the entire block, including all the
        // unrelated branches, even when no multi-statement window was tried.
        if body.is_empty() {
            return self.last(stmts, tail);
        }
        let middle = self.middle(stmts).clone();
        let contiguous = tail + 1 - first == real.len();
        if contiguous && !matches!(stmts[tail], Statement::If(_)) {
            return Window { statements: middle, range: first..tail + 1 };
        }
        let mut out = Vec::with_capacity(real.len());
        out.extend(body.iter().map(|&k| middle[k].clone()));
        out.push(self.last(stmts, tail)[0].clone());
        Window::owned(out)
    }
}

/// One statement of a window as `canon_recurse` gives it: its child blocks
/// canonicalized, a select diamond fused, and in tail position a trailing
/// return diamond too.
fn canon_statement(statement: Statement, tail: bool) -> Statement {
    let mut statement = [canon_children_owned(statement, tail)];
    fuse_assign_diamond(&mut statement[0]);
    if tail {
        fuse_return_diamond(&mut statement);
    }
    let [statement] = statement;
    statement
}

/// Tail-canon of the contiguous window `stmts[start..start+w]`, memoized in `cache`.
/// Equal to `canon_recurse(canon_top(&stmts[start..start+w], true), true)`;
/// the only effect is that repeated requests pay the deep copy once.
fn canon_window(
    cache: &mut CanonCache,
    t: &Target,
    stmts: &[Statement],
    start: usize,
    w: usize,
) -> Window {
    if let Some(c) = cache.windows.get(&(start, w)) {
        return c.clone();
    }
    dprof::inc(&dprof::CANON_RECURSE_CALLS, 1);
    crate::telemetry::count("canonicalize_calls", 1);
    let _t = dprof::T::new(&dprof::CANON_RECURSE_US);
    // An exhausted budget refuses the whole position (`try_match_at`); the
    // empty window built in its place matches no pattern.
    let nodes = cache.nodes(stmts, start, w);
    if t.search.exhausted() || !t.search.spend(nodes) {
        return Window::default();
    }
    let c = cache.canonical(stmts, start, w);
    #[cfg(debug_assertions)]
    {
        let whole = canon_recurse(canon_top(&stmts[start..start + w], true), true);
        debug_assert_eq!(format!("{:?}", &*c), format!("{whole:?}"), "the window from canonical statements is its canon");
    }
    cache.windows.insert((start, w), c.clone());
    c
}

/// `tail` = whether this block sits in the function's tail-control position, i.e.
/// a `return` here exits with *nothing* of the function left to run after it.
///
/// Stripping a trailing void `return` (N1) and folding guards (N3) are sound
/// ONLY at tail position. A `return` inside a non-tail nested block is non-local:
/// it skips not just the rest of *this* block but every statement after the
/// enclosing block too. Folding `if c then return end; REST` into
/// `if not c then REST end` there would wrongly let that outer continuation run
/// when the guard fires — conflating two different control flows. So below tail
/// position we leave returns intact; a surviving void return then trips the
/// `block_has_return` refusal gate (for patterns) / `plain_blocked` gate (for
/// candidates), keeping detection consistent and sound.
fn canon_tail(stmts: &[Statement], tail: bool) -> Vec<Statement> {
    let canonical = canon_recurse(canon_top(stmts, tail), tail);
    if tail { canonical } else { nest_value_return_guards(canonical) }
}

/// Below the function's tail a `return` still ends every path it is on, so
/// the statements after an `if` that returns a value on all its paths but
/// one belong on that path: `if a then return x end; if b then return y
/// end; REST` is `if a then return x elseif b then return y else REST end`.
/// A value helper's loop body returns in the first shape, its inlined copy
/// leaves through `break`s structured in the second (`match_value_loop`).
/// Blocks with a void `return` are left as written: the CPS matcher reads
/// their guards as they are.
fn nest_value_return_guards(stmts: Vec<Statement>) -> Vec<Statement> {
    fn returns(stmts: &[Statement], void: &mut bool, value: &mut bool) {
        for statement in stmts {
            match statement {
                Statement::Return(ret) if ret.values.is_empty() => *void = true,
                Statement::Return(_) => *value = true,
                Statement::If(branch) => {
                    returns(&branch.then_block.lock().0, void, value);
                    returns(&branch.else_block.lock().0, void, value);
                }
                _ => {}
            }
        }
    }
    let at = stmts.iter().position(|statement| {
        let Statement::If(branch) = statement else { return false };
        let (mut void, mut value) = (false, false);
        returns(std::slice::from_ref(statement), &mut void, &mut value);
        value && !void && is_open_guard(branch)
    });
    let Some(at) = at else { return stmts };
    if stmts[at + 1..].iter().all(is_match_trivia) {
        return stmts;
    }
    let mut stmts = stmts;
    let rest = nest_value_return_guards(stmts.split_off(at + 1));
    let guard = stmts.pop().expect("the guard");
    stmts.extend(graft(vec![guard], rest));
    stmts
}

/// The *top-level* (non-recursive) half of canon: the only edits that change the
/// statement count — N2 (drop `Empty`), and at tail N1 (drop a trailing void
/// `return`) and N3 (un-guard). It does NOT descend into nested blocks, so
/// `canon_top(w, tail).len() == canon_tail(w, tail).len()` exactly (the recursive
/// half is a 1:1 statement map). Callers use this to reject a candidate window by
/// length *before* paying for the deep nested-block rebuild in `canon_recurse`.
fn canon_top(stmts: &[Statement], tail: bool) -> Vec<Statement> {
    // N2: drop Empty placeholders (runtime no-ops), symmetrically in pattern
    // and candidate, so they never perturb the length gates.
    let mut s: Vec<Statement> = stmts.iter().filter(|st| !is_match_trivia(st)).cloned().collect();
    if tail {
        // N1: drop a trailing void return at THIS (tail) level (implicit-return no-op).
        if matches!(s.last(), Some(Statement::Return(r)) if r.values.is_empty()) {
            s.pop();
        }
        // N3: un-guard at THIS (tail) level — the guards' `[return]` then-blocks
        // are still intact here (we have NOT yet recursed into child blocks).
        s = unguard(s);
    }
    s
}

/// The bodies of the function literals a function kept aside ([`Orphan`]),
/// scanned as any function's: the helpers copied into them become calls
/// there too, so the literal reads as its copies do once those are calls.
fn scan_orphan_bodies(
    orphans: &[(RcLocal, Closure)],
    targets: &[Target],
    decl_map: &FxHashMap<RcLocal, std::ops::Range<usize>>,
    active: &[usize],
    newly: &mut Progress,
) {
    for (_, closure) in orphans {
        let fp = Arc::as_ptr(&closure.function.0);
        let active = function_scope(active, targets, fp, newly);
        let mut function = closure.function.0.lock();
        let function = &mut *function;
        if let Some(lines) = &newly.lines {
            lines.protos.borrow_mut().insert(fp, function.bytecode_proto_id);
        }
        deinline_block(
            &mut function.body.0,
            targets,
            decl_map,
            &active,
            &[],
            &Enclosing::function(&function.parameters),
            Some(fp),
            true,
            true,
            false,
            newly,
        );
    }
}

/// The targets in scope in the body of function `fp`, nested where `active`
/// are, with its own orphans, which stand for its code in place of their
/// twins around it (`onShop`'s literal, and the chunk's made by its copies
/// inlined there). An orphan around it stays: Luau may have inlined a
/// local function's every call in functions nested in its own.
fn function_scope<'a>(active: &'a [usize], targets: &[Target], fp: FnPtr, newly: &Progress) -> std::borrow::Cow<'a, [usize]> {
    let Some(own) = newly.orphan_scopes.get(&Some(fp)) else { return std::borrow::Cow::Borrowed(active) };
    let twin = |index: usize| newly.orphan_twins.get(&targets[index].f_local);
    let shadowed = |index: usize| twin(index).is_some_and(|class| own.iter().any(|&mine| twin(mine) == Some(class)));
    std::borrow::Cow::Owned(active.iter().copied().filter(|&index| !shadowed(index)).chain(own.iter().copied()).collect())
}

/// A declaration of one local that runs no code and reads nothing: `local
/// y = <literal>` (or `nil`, or none), or a table of such values (`local
/// list = { {1, 2}, {60} }`). Evaluated earlier, it gives the same. (An
/// empty table, the most common declaration, is left out: no copy was seen
/// to hold one, and each would cost a retry.)
fn inert_declaration(statement: &Statement) -> bool {
    fn inert(value: &RValue) -> bool {
        match value {
            RValue::Literal(_) => true,
            RValue::Table(table) => table.0.iter().all(|(key, item)| key.as_ref().is_none_or(|key| matches!(key, RValue::Literal(_))) && inert(item)),
            _ => false,
        }
    }
    matches!(statement, Statement::Assign(declaration)
        if declaration.prefix
            && !declaration.parallel
            && matches!(declaration.left.as_slice(), [LValue::Local(_)])
            && match declaration.right.as_slice() {
                [] => true,
                [RValue::Table(table)] => !table.0.is_empty() && inert(&declaration.right[0]),
                [value] => inert(value),
                _ => false,
            })
}

/// Whether an `if` of `pattern` (at any depth) tests parameter `param` with
/// a condition that unifies with `guard`, the parameter standing for a
/// local of the site: the argument the guard tests.
fn tests_like(t: &Target, pattern: &[Statement], guard: &RValue, param: &RcLocal) -> bool {
    pattern.iter().any(|statement| {
        let tests = |condition: &RValue| {
            let mut b = Bindings::default();
            unify_rvalue(&t.ctx(), condition, guard, &mut b).is_ok() && matches!(b.params.get(param), Some(RValue::Local(_)))
        };
        matches!(statement, Statement::If(branch) if tests(&branch.condition))
            || nested_blocks(statement).iter().any(|block| tests_like(t, &block.lock().0, guard, param))
    })
}

/// An [`inert_declaration`] right after `stmts[i]`, or one further: one a
/// copy starting at `i` may hold although it is the caller's.
fn interleaved_declaration(stmts: &[Statement], i: usize) -> Option<usize> {
    stmts.get(i)?;
    (i + 1..=(i + 2).min(stmts.len().saturating_sub(2))).find(|&at| inert_declaration(&stmts[at]))
}

/// The most statements past a copy a literal result of it may be declared
/// ([`distant_literal_results`]).
const LITERAL_RESULT_DISTANCE: usize = 16;

/// For each target in `ordered` whose pattern ends declaring a returned
/// local with a literal, where its copy starting at `i` would end without
/// that declaration: the index right after the copy and a later `local y
/// = <that literal>` no statement between reads.
fn distant_literal_results(stmts: &[Statement], i: usize, ordered: &[usize], targets: &[Target]) -> Vec<(usize, usize)> {
    let mut found: Vec<(usize, usize)> = Vec::new();
    for &index in ordered {
        let t = &targets[index];
        let Some(Statement::Assign(last)) = t.pat.last() else { continue };
        let ([LValue::Local(result)], [RValue::Literal(literal)]) = (last.left.as_slice(), last.right.as_slice()) else { continue };
        if !last.prefix || !t.returns.contains(result) {
            continue;
        }
        // Right after the copy's statements before that declaration.
        let mut end = i;
        let mut left = t.pat.len() - 1;
        while left > 0 && end < stmts.len() {
            if !is_match_trivia(&stmts[end]) {
                left -= 1;
            }
            end += 1;
        }
        if left > 0 || end >= stmts.len() {
            continue;
        }
        let declares = |statement: &Statement| {
            matches!(statement, Statement::Assign(declaration)
                if declaration.prefix
                    && !declaration.parallel
                    && matches!(declaration.left.as_slice(), [LValue::Local(_)])
                    && matches!(declaration.right.as_slice(), [RValue::Literal(value)] if value == literal))
        };
        if declares(&stmts[end]) {
            continue;
        }
        let Some(at) = (end + 1..stmts.len().min(end + 1 + LITERAL_RESULT_DISTANCE)).find(|&at| declares(&stmts[at])) else { continue };
        let Statement::Assign(declaration) = &stmts[at] else { unreachable!() };
        let LValue::Local(local) = &declaration.left[0] else { unreachable!() };
        if count_local_reads(&stmts[end..at], local) == 0 && !found.contains(&(end, at)) {
            found.push((end, at));
        }
    }
    found
}

/// The reads of `local` inside `value` below its root.
fn arg_nested_reads(value: &RValue, local: &RcLocal) -> usize {
    let mut count = 0;
    value.visit_rvalues(&mut |child| {
        count += usize::from(matches!(child, RValue::Local(read) if read == local)) + arg_nested_reads(child, local);
        true
    });
    count
}

/// `local z = <value>` of one local.
fn is_initialized_declaration(statement: &Statement) -> bool {
    matches!(statement, Statement::Assign(declaration)
        if declaration.prefix && !declaration.parallel && declaration.left.len() == 1 && declaration.right.len() == 1)
}

/// For an `if` with no `else` whose condition is `and`ed (`a and b and c`):
/// each split into the first conditions and the `if` of the others with its
/// block, the latter widest first (`(a, if b and c then S end)`, `(a and b,
/// if c then S end)`).
fn joined_guard_splits(statement: &Statement) -> Vec<(RValue, Statement)> {
    fn conjuncts(condition: &RValue, out: &mut Vec<RValue>) {
        match condition {
            RValue::Binary(Binary { operation: BinaryOperation::And, left, right, .. }) => {
                conjuncts(left, out);
                conjuncts(right, out);
            }
            other => out.push(other.clone()),
        }
    }
    let joined = |parts: &[RValue]| {
        parts.iter().cloned().reduce(|left, right| Binary::new(left, right, BinaryOperation::And).into()).expect("a condition")
    };
    let Statement::If(node) = statement else { return Vec::new() };
    if !matches!(node.condition, RValue::Binary(Binary { operation: BinaryOperation::And, .. })) || !node.else_block.lock().0.is_empty() {
        return Vec::new();
    }
    let mut parts = Vec::new();
    conjuncts(&node.condition, &mut parts);
    let block = node.then_block.lock().0.clone();
    // The others nested one per `if` too, as a helper's guards un-guard
    // (`if p ~= nil then if not seen[p] then S end end`).
    let nested = |parts: &[RValue]| {
        parts.iter().rev().fold(block.clone(), |inner, part| vec![If::new(part.clone(), Block(inner), Block::default()).into()])
    };
    let mut splits = Vec::new();
    for k in 1..parts.len() {
        let outer = joined(&parts[..k]);
        splits.push((outer.clone(), If::new(joined(&parts[k..]), Block(block.clone()), Block::default()).into()));
        if parts.len() - k > 1 {
            splits.push((outer, nested(&parts[k..]).remove(0)));
        }
    }
    splits
}

/// Replace `if c then x = a else x = b end` with `x = <select_value(c, a, b)>`,
/// the form SSA gives a register select when it can. Matching fuses it on both
/// sides, so a helper and its inlined copy agree whichever of them SSA fused.
fn fuse_assign_diamond(statement: &mut Statement) {
    fn single_store(block: &Block) -> Option<(RcLocal, RValue)> {
        let mut real = block.0.iter().filter(|s| !matches!(s, Statement::Empty(_)));
        match (real.next(), real.next()) {
            (Some(Statement::Assign(a)), None)
                if !a.prefix && !a.parallel && !a.compound && a.left.len() == 1 && a.right.len() == 1 =>
            {
                let LValue::Local(local) = &a.left[0] else { return None };
                Some((local.clone(), a.right[0].clone()))
            }
            _ => None,
        }
    }
    let Statement::If(f) = &*statement else {
        return;
    };
    let (Some((then_local, then_value)), Some((else_local, else_value))) =
        (single_store(&f.then_block.lock()), single_store(&f.else_block.lock()))
    else {
        return;
    };
    if then_local != else_local {
        return;
    }
    let mut condition = f.condition.clone();
    if let Some(value) = crate::select_value(&mut condition, then_value, else_value) {
        *statement = Statement::Assign(Assign {
            node_origin: Default::default(),
            left: vec![LValue::Local(then_local)],
            right: vec![value],
            prefix: false,
            parallel: false,
            compound: false,
        });
    }
}

/// `local u = E; return u or b` (or `u and b`) as `return E or b`: the step SSA
/// takes after fusing a select that read `u` twice into one that reads it
/// once, which is how the copy Luau inlined into a caller reads. `u` must be
/// read only there, first, and not by `E`. Nested blocks only: the top-level
/// statement count of a window is what the length gates measure.
fn fold_select_temp(stmts: &mut Vec<Statement>) {
    let real: Vec<usize> = (0..stmts.len()).filter(|&i| !is_match_trivia(&stmts[i])).collect();
    let [.., decl_at, ret_at] = real[..] else { return };
    let (Statement::Assign(decl), Statement::Return(ret)) = (&stmts[decl_at], &stmts[ret_at]) else {
        return;
    };
    let ([LValue::Local(temp)], [init], [RValue::Binary(select)]) =
        (decl.left.as_slice(), decl.right.as_slice(), ret.values.as_slice())
    else {
        return;
    };
    if !decl.prefix
        || decl.parallel
        || !matches!(select.operation, BinaryOperation::Or | BinaryOperation::And)
        || !matches!(select.left.as_ref(), RValue::Local(read) if read == temp)
        || select.right.any_local_read(&mut |read| read == temp)
        || init.any_local_read(&mut |read| read == temp)
        || !is_scalar_return_value(init)
    {
        return;
    }
    let folded = Binary::new(init.clone(), select.right.as_ref().clone(), select.operation).into();
    stmts[ret_at] = Statement::Return(Return { node_origin: Default::default(), values: vec![folded] });
    stmts.remove(decl_at);
}

/// Replace a trailing `if c then return a else return b end` (one scalar value
/// each) with `return <select_value(c, a, b)>`. One statement for one, so the
/// canonical length is unchanged.
fn fuse_return_diamond(stmts: &mut [Statement]) {
    // One value each: a scalar, or a call adjusted to one result
    // (`return (f())`), which the select reads as an operand.
    fn single_value(block: &Block) -> Option<RValue> {
        let mut real = block.0.iter().filter(|s| !matches!(s, Statement::Empty(_)));
        match (real.next(), real.next()) {
            (Some(Statement::Return(r)), None)
                if r.values.len() == 1
                    && (is_scalar_return_value(&r.values[0]) || matches!(r.values[0], RValue::Select(_))) =>
            {
                Some(r.values[0].clone())
            }
            _ => None,
        }
    }
    let Some(Statement::If(f)) = stmts.last() else {
        return;
    };
    let (Some(then_value), Some(else_value)) =
        (single_value(&f.then_block.lock()), single_value(&f.else_block.lock()))
    else {
        return;
    };
    let mut condition = f.condition.clone();
    if let Some(value) = crate::select_value(&mut condition, then_value, else_value) {
        *stmts.last_mut().unwrap() = Statement::Return(Return {
            node_origin: Default::default(),
            values: vec![value],
        });
    }
}

/// The recursive half of canon: canonicalise each statement's child blocks.
/// A 1:1 statement map, so it never changes the count produced by `canon_top`.
/// Tail-position only propagates to the LAST statement's branches (and never
/// into loop bodies, where a `return` exits across iterations + the loop).
fn canon_recurse(s: Vec<Statement>, tail: bool) -> Vec<Statement> {
    let n = s.len();
    // Consume the owned Vec by value: a leaf statement (Assign/Call/Return/…) is
    // MOVED through untouched — no second deep clone — since `canon_top` already
    // produced this owned Vec. Only the block-bearing statements are rebuilt (their
    // child blocks are re-canon'd into fresh `Block`s; the shared original block Arc
    // must not be mutated). This halves the per-leaf clone cost in the hot matcher.
    let mut s: Vec<Statement> = s
        .into_iter()
        .enumerate()
        .map(|(j, st)| canon_children_owned(st, tail && j + 1 == n))
        .collect();
    // Select diamonds are matched in their `and`/`or` form, the one SSA gives
    // the copy Luau inlined into a caller where the value lands in a register
    // (`if c then return a end return b` ~ `v = c and a or b`). Post-order, so
    // a chain of them fuses inside out as SSA does. One statement for one:
    // `canon_top_len` still describes the result.
    for statement in &mut s {
        fuse_assign_diamond(statement); // N5, any level
    }
    if tail {
        fuse_return_diamond(&mut s); // N4, a trailing return diamond
    }
    s
}

fn canon_children_owned(s: Statement, tail: bool) -> Statement {
    let arm = |block: &Block| {
        let mut stmts = canon_tail(&block.0, tail);
        if tail {
            fold_select_temp(&mut stmts);
        }
        stmts
    };
    match s {
        Statement::If(f) => Statement::If(If::new(
            f.condition,
            Block(arm(&f.then_block.lock())),
            Block(arm(&f.else_block.lock())),
        )),
        Statement::While(w) => Statement::While(While::new(
            w.condition,
            Block(canon_tail(&w.block.lock().0, false)),
        )),
        Statement::Repeat(r) => Statement::Repeat(Repeat::new(
            r.condition,
            Block(canon_tail(&r.block.lock().0, false)),
        )),
        Statement::NumericFor(nf) => Statement::NumericFor(Box::new(NumericFor {
            block: Arc::new(Mutex::new(Block(canon_tail(&nf.block.lock().0, false)))),
            initial: nf.initial,
            limit: nf.limit,
            step: nf.step,
            counter: nf.counter,
        })),
        Statement::GenericFor(gf) => Statement::GenericFor(GenericFor {
            res_locals: gf.res_locals,
            right: gf.right,
            block: Arc::new(Mutex::new(Block(canon_tail(&gf.block.lock().0, false)))),
            origin: gf.origin,
        }),
        other => other,
    }
}

/// `canon_top` already cloned these statements, including their expression
/// origins. Consume that owned copy: cloning it again only repeats payload and
/// operand allocations (Origin::clone's `cloned` flag is already set). Child
/// block Arcs remain shared, so their early-return prefix still needs a clone.
fn unguard(stmts: Vec<Statement>) -> Vec<Statement> {
    unguard_owned(stmts.into_iter())
}

fn unguard_owned(mut stmts: std::vec::IntoIter<Statement>) -> Vec<Statement> {
    let mut out: Vec<Statement> = Vec::new();
    while let Some(statement) = stmts.next() {
        if let Statement::If(f) = &statement {
            // A guard may do work before returning:
            // `if cond then PREFIX; return [X] end; REST`.  Re-nest the shared
            // continuation into the exact structured form produced at inlined
            // sites: `if not cond then REST else PREFIX; return X end`.  For a
            // void return the terminal return is omitted; tail fall-through is
            // equivalent and `PREFIX` remains in the else arm.
            let guard: Option<(Vec<Statement>, Option<RValue>)> = {
                let then = f.then_block.lock();
                let els = f.else_block.lock();
                if els.0.is_empty() {
                    match then.0.split_last() {
                        Some((Statement::Return(r), prefix)) if r.values.is_empty() => {
                            Some((prefix.to_vec(), None))
                        }
                        Some((Statement::Return(r), prefix)) if r.values.len() == 1 => {
                            Some((prefix.to_vec(), Some(r.values[0].clone())))
                        }
                        _ => None,
                    }
                } else {
                    None
                }
            };
            let open = guard.is_none() && is_open_guard(f);
            let distributes = guard.is_none() && !open && distributes_return(f, stmts.as_slice());
            if let Some((mut early_prefix, ret_val)) = guard {
                if !stmts.as_slice().is_empty() {
                    let Statement::If(f) = statement else { unreachable!() };
                    let cond = f.condition;
                    let folded = unguard_owned(stmts);
                    if let Some(x) = ret_val {
                        early_prefix.push(Statement::Return(Return { node_origin: Default::default(), values: vec![x] }));
                    }
                    out.push(Statement::If(If::new(
                        negate_canon(cond),
                        Block(folded),
                        Block(early_prefix),
                    )));
                    return out;
                }
            } else if open && !stmts.as_slice().is_empty() {
                let folded = unguard_owned(stmts);
                out.extend(graft(vec![statement], folded));
                return out;
            } else if distributes {
                let rest: Vec<Statement> = stmts.filter(|s| !is_match_trivia(s)).collect();
                out.extend(graft_all(vec![statement], &rest));
                return out;
            }
        }
        out.push(statement);
    }
    out
}

/// Paths through `stmts` that fall off its end (0 when every one returns), or
/// `None` for a leaf canon does not fold across: a multi-value return, or
/// control that leaves the block another way.
fn open_ends(stmts: &[Statement]) -> Option<usize> {
    match stmts.iter().rev().find(|s| !is_match_trivia(s)) {
        None => Some(1),
        Some(Statement::Return(r)) => (r.values.len() <= 1).then_some(0),
        Some(Statement::If(f)) => {
            let then = open_ends(&f.then_block.lock().0)?;
            let els = open_ends(&f.else_block.lock().0)?;
            Some(then + els)
        }
        Some(Statement::Break(_) | Statement::Continue(_) | Statement::Goto(_) | Statement::Label(_)) => None,
        Some(_) => Some(1),
    }
}

/// An `if` that returns on every path but one, beyond the single guard: what
/// follows it runs only on that path, so it belongs at that path's end
/// (`if a then return x elseif b then return y end REST` is `if a then return
/// x elseif b then return y else REST end`).
fn is_open_guard(f: &If) -> bool {
    let then = open_ends(&f.then_block.lock().0);
    let els = open_ends(&f.else_block.lock().0);
    matches!((then, els), (Some(a), Some(b)) if a + b == 1)
}

/// `stmts` with `rest` placed at its one open end (see `open_ends`). Blocks
/// are shared, so a grafted `if` is rebuilt rather than changed in place.
fn graft(mut stmts: Vec<Statement>, rest: Vec<Statement>) -> Vec<Statement> {
    if let Some(at) = stmts.iter().rposition(|s| !is_match_trivia(s))
        && let Statement::If(f) = &stmts[at]
    {
        let then = f.then_block.lock().0.clone();
        let els = f.else_block.lock().0.clone();
        let (then, els) = if open_ends(&then) == Some(1) {
            (graft(then, rest), els)
        } else {
            (then, graft(els, rest))
        };
        stmts[at] = If::new(f.condition.clone(), Block(then), Block(els)).into();
        return stmts;
    }
    stmts.extend(rest);
    stmts
}

/// E1, return distribution: an `if` that returns on some path and falls
/// off its end on two or more others, followed by nothing but one `return`
/// of one value. That `return` belongs at each of those ends, where the
/// copy Luau inlined for a value stores the result (`if a then return true
/// end; if b then ...; if c then return true end end; return false`, whose
/// `return false` closes both the `b` and the `not b` paths). Each path
/// still runs one copy of it, the last thing it runs. An `if` that never
/// returns keeps the `return` after it, as its copies keep the store.
fn distributes_return(f: &If, rest: &[Statement]) -> bool {
    let mut real = rest.iter().filter(|s| !is_match_trivia(s));
    let (Some(Statement::Return(ret)), None) = (real.next(), real.next()) else { return false };
    ret.values.len() == 1 && is_distributing_if(f)
}

/// The `if` half of [`distributes_return`]: two or more open ends
/// ([`open_ends`]) and a `return` on some path.
fn is_distributing_if(f: &If) -> bool {
    let then = f.then_block.lock();
    let els = f.else_block.lock();
    matches!((open_ends(&then.0), open_ends(&els.0)), (Some(a), Some(b)) if a + b >= 2)
        && (block_has_return(&then.0) || block_has_return(&els.0))
}

/// `stmts` with a copy of `rest` at every path that falls off its end
/// (see [`distributes_return`]).
fn graft_all(mut stmts: Vec<Statement>, rest: &[Statement]) -> Vec<Statement> {
    if open_ends(&stmts) == Some(0) {
        return stmts;
    }
    if let Some(at) = stmts.iter().rposition(|s| !is_match_trivia(s))
        && let Statement::If(f) = &stmts[at]
    {
        let then = graft_all(f.then_block.lock().0.clone(), rest);
        let els = graft_all(f.else_block.lock().0.clone(), rest);
        stmts[at] = If::new(f.condition.clone(), Block(then), Block(els)).into();
        return stmts;
    }
    stmts.extend(rest.iter().cloned());
    stmts
}

/// The foldable-guard shape `unguard` collapses: `if cond then return [X] end`
/// (empty else, then-block a single 0-or-1-value return). Factored out so
/// `canon_top_len` computes the post-unguard length using the EXACT same predicate
/// `unguard` folds on (no drift); `canon_top_len`'s debug_assert cross-checks the
/// whole length against the real `canon_top`.
fn is_foldable_guard(s: &Statement) -> bool {
    if let Statement::If(f) = s {
        let guard = {
            let then = f.then_block.lock();
            let els = f.else_block.lock();
            els.0.is_empty()
                && matches!(then.0.last(), Some(Statement::Return(r)) if r.values.len() <= 1)
        };
        guard || is_open_guard(f)
    } else {
        false
    }
}

/// `canon_top(stmts, tail).len()` WITHOUT allocating the canon'd Vec — a hot-path
/// pre-filter so the per-width matcher loops pay the `canon_top` + `canon_recurse`
/// allocations only on a window whose canon'd length actually equals the pattern
/// length (the common case in the width scan is a NON-match). Mirrors `canon_top`
/// exactly: count non-trivia (N2); at tail, drop a trailing void return (N1) then
/// apply `unguard`'s length effect (N3 — the FIRST foldable guard that has a
/// following effective statement folds everything after it into one `If`, so the
/// length becomes that guard's index + 1; otherwise no change). The debug_assert
/// pins it to the real `canon_top` length in debug / test builds.
fn canon_top_len(stmts: &[Statement], tail: bool) -> usize {
    let n = canon_top_len_of(stmts.iter(), tail);
    debug_assert_eq!(
        n,
        canon_top(stmts, tail).len(),
        "canon_top_len must mirror canon_top length exactly"
    );
    n
}

/// `canon_top_len` over statements that need not be contiguous (a callee
/// prefix followed by a region, without building the joined window).
fn canon_top_len_of<'a, I>(stmts: I, tail: bool) -> usize
where
    I: DoubleEndedIterator<Item = &'a Statement> + Clone,
{
    dprof::inc(&dprof::CANON_TOP_LEN_CALLS, 1);
    crate::telemetry::count("canonical_top_length_calls", 1);
    let _t = dprof::T::new(&dprof::CANON_TOP_LEN_US);
    let total = stmts.clone().filter(|s| !is_match_trivia(s)).count();
    if !tail || total == 0 {
        return total;
    }
    // N1: drop a trailing void return (the LAST non-trivia statement).
    let last_void = stmts
        .clone()
        .rev()
        .find(|s| !is_match_trivia(s))
        .is_some_and(|s| matches!(s, Statement::Return(r) if r.values.is_empty()));
    let effective = total - usize::from(last_void);
    // N3: unguard folds at the first foldable guard that has a following
    // (within-`effective`) statement -> top-level length is its index + 1.
    let mut len = effective;
    // E1: the last two, an `if` taking a copy of the `return` after it.
    let mut last_two: [Option<&Statement>; 2] = [None, None];
    for (idx, s) in stmts
        .filter(|s| !is_match_trivia(s))
        .take(effective)
        .enumerate()
    {
        if idx + 1 < effective && is_foldable_guard(s) {
            return idx + 1;
        }
        last_two = [last_two[1], Some(s)];
    }
    if let [Some(Statement::If(f)), Some(last)] = last_two
        && distributes_return(f, std::slice::from_ref(last))
    {
        len -= 1;
    }
    len
}

/// A cheap hash prefilter key for the FIRST statement a Void / AtPrefix-Value
/// pattern unifies against — the fixed NAME the exact unifier requires to match: a
/// method name (`unify_method` compares `a.method == d.method`) or a global-call
/// callee name (`unify_call` -> `unify_rvalue` on a `Global`, compared by value).
/// `None` when the head has no such fixed name (a param-hole callee, an `Assign` /
/// `If` head, …); the key then cannot discriminate and the full match runs as
/// before. SOUNDNESS: if two heads carry DIFFERENT fixed names here, `unify_stmt`
/// MUST fail, so skipping on a key mismatch is false-negative-free. A hash COLLISION
/// only causes a missed skip (a redundant full match), never a wrong skip — so a
/// u64 digest is safe. Cuts the per-position work where many same-variant targets
/// (e.g. lots of `x:Method()` helpers) share `pat0_kind` but differ by name.
fn stmt_anchor_key(s: &Statement) -> Option<u64> {
    use core::hash::{Hash, Hasher};
    let mut h = rustc_hash::FxHasher::default();
    match s {
        Statement::MethodCall(m) => {
            0u8.hash(&mut h);
            m.method.hash(&mut h);
            Some(h.finish())
        }
        Statement::Call(c) => match c.value.as_ref() {
            RValue::Global(g) => {
                1u8.hash(&mut h);
                g.0.hash(&mut h);
                Some(h.finish())
            }
            _ => None,
        },
        // Only the value's root: the unifier compares it structurally, and a
        // pattern parameter there yields no key. The assigned target may not
        // be used - a pattern `t[p] = v` also matches a site `t.Name = v`.
        Statement::Assign(a) if a.right.len() == 1 => match &a.right[0] {
            RValue::MethodCall(m) | RValue::Select(Select::MethodCall(m)) => {
                2u8.hash(&mut h);
                m.method.hash(&mut h);
                Some(h.finish())
            }
            RValue::Call(c) | RValue::Select(Select::Call(c)) => match c.value.as_ref() {
                RValue::Global(g) => {
                    3u8.hash(&mut h);
                    g.0.hash(&mut h);
                    Some(h.finish())
                }
                _ => None,
            },
            RValue::Index(index) => match index.right.as_ref() {
                RValue::Literal(Literal::String(key)) => {
                    4u8.hash(&mut h);
                    key.hash(&mut h);
                    Some(h.finish())
                }
                _ => None,
            },
            _ => None,
        },
        _ => None,
    }
}

// ===================================================================
// Unifier
// ===================================================================

fn unify_block(
    t: &Target,
    pat: &[Statement],
    cand: &[Statement],
    b: &mut Bindings,
) -> Result<(), ()> {
    if pat.len() != cand.len() {
        if unify_guarded_select(t, pat, cand, b).is_ok() {
            return Ok(());
        }
        // Leaf elision: a block ending `return x` against the same block
        // without it, where `x` is what the result local already holds on
        // this path ([`is_elided_leaf`]): the identity parameter pre-bound
        // to it, the helper's own local in its register, or `nil` it was
        // declared with. Nothing in the block stores into the result, which
        // only the leaves of the region write.
        return match pat.split_last() {
            Some((last, rest)) if rest.len() == cand.len() && is_elided_leaf(std::slice::from_ref(last), b) => {
                for (p, c) in rest.iter().zip(cand) {
                    unify_stmt(t, p, c, b)?;
                }
                Ok(())
            }
            // `return result` where the copy keeps the helper's `result` in
            // the result local itself (`local ok, result = invoke()`): no
            // store on that path.
            Some((last, rest)) if rest.len() == cand.len() && t.kind == TKind::Value && let Some(kept) = returned_local(last, b) => {
                for (p, c) in rest.iter().zip(cand) {
                    unify_stmt(t, p, c, b)?;
                }
                match &b.result {
                    Some(result) if *result != kept => Err(()),
                    Some(_) => Ok(()),
                    None => {
                        b.result = Some(kept);
                        Ok(())
                    }
                }
            }
            // `local v = E; S; return v` where the copy computed `v` in the
            // result itself (`r = E; S`): `S` neither reads nor writes `v`,
            // so `E` is what the helper returns, stored where it is made.
            Some((Statement::Return(ret), rest)) if rest.len() == cand.len() && t.kind == TKind::Value
                && let Some((at, store)) = returned_declaration(ret, rest) =>
            {
                let mut trial = b.clone();
                for (index, (p, c)) in rest.iter().zip(cand).enumerate() {
                    unify_stmt(t, if index == at { &store } else { p }, c, &mut trial)?;
                }
                *b = trial;
                Ok(())
            }
            // A value the copy computed into a temp its next statement reads
            // once (`local t = data and data.alive; r = not t`), where the
            // helper reads it in place.
            _ if cand.len() > pat.len() && let Some(folded) = fold_site_temps(t, cand) && folded.len() == pat.len() => {
                let folded = order_stores_like(pat, &folded, b).into_owned();
                unify_statements(t, pat, &folded, b)
            }
            _ => Err(()),
        };
    }
    let cand = order_stores_like(pat, cand, b);
    unify_statements(t, pat, &cand, b)
}

/// The most locals a declaration bound as a set may have ([`unify_statements`]).
const MAX_JOINT_DECLARATION: usize = 4;

/// [`unify_block`]'s pairwise walk. A declaration of several locals
/// without values binds them as a set, in the order the rest of the block
/// unifies with: the copy's declarer orders them its own way (`local err,
/// count` for a helper's `count, err`).
fn unify_statements(t: &Target, pat: &[Statement], cand: &[Statement], b: &mut Bindings) -> Result<(), ()> {
    for (index, (p, c)) in pat.iter().zip(cand).enumerate() {
        if let (Some(pattern), Some(site)) = (bare_declaration(p), bare_declaration(c))
            && pattern.len() > 1
            && pattern.len() == site.len()
            && pattern.len() <= MAX_JOINT_DECLARATION
        {
            let ctx = t.ctx();
            let (pattern, site): (Vec<&RcLocal>, Vec<&RcLocal>) =
                (pattern.iter().filter_map(LValue::as_local).collect(), site.iter().filter_map(LValue::as_local).collect());
            for order in permutations(site.len()) {
                let mut trial = b.clone();
                if pattern.iter().zip(&order).all(|(local, &at)| unify_local(&ctx, local, site[at], &mut trial).is_ok()) {
                    let rest = order_stores_like(&pat[index + 1..], &cand[index + 1..], &trial);
                    if unify_statements(t, &pat[index + 1..], &rest, &mut trial).is_ok() {
                        *b = trial;
                        return Ok(());
                    }
                }
            }
            return Err(());
        }
        unify_stmt(t, p, c, b)?;
    }
    Ok(())
}

/// Every order of `0..n`, the identity first.
fn permutations(n: usize) -> Vec<Vec<usize>> {
    if n == 0 {
        return vec![Vec::new()];
    }
    let mut out = Vec::new();
    for rest in permutations(n - 1) {
        for at in (0..=rest.len()).rev() {
            let mut order = rest.clone();
            order.insert(at, n - 1);
            out.push(order);
        }
    }
    out
}

/// `cand` with each run of stores into locals put in the order the
/// pattern's run stores into the locals bound to its own: the copy stores
/// a helper's results in its own order (`return nil, nil`), which nothing
/// tells apart where every value is a literal or a local no store of the
/// run writes.
fn order_stores_like<'a>(pat: &[Statement], cand: &'a [Statement], b: &Bindings) -> std::borrow::Cow<'a, [Statement]> {
    fn store(statement: &Statement) -> Option<(&RcLocal, &RValue)> {
        match statement {
            Statement::Assign(store) if !store.prefix && !store.parallel && !store.compound => match (store.left.as_slice(), store.right.as_slice()) {
                ([LValue::Local(local)], [value]) => Some((local, value)),
                _ => None,
            },
            _ => None,
        }
    }
    let mut out: Option<Vec<Statement>> = None;
    let mut start = 0;
    while start < pat.len().min(cand.len()) {
        let mut end = start;
        while end < pat.len().min(cand.len()) && store(&pat[end]).is_some() && store(&cand[end]).is_some() {
            end += 1;
        }
        if end - start >= 2 {
            let targets: Vec<&RcLocal> = cand[start..end].iter().filter_map(|statement| store(statement).map(|(local, _)| local)).collect();
            let independent = cand[start..end].iter().all(|statement| {
                let (_, value) = store(statement).unwrap();
                match value {
                    RValue::Literal(_) => true,
                    RValue::Local(read) => !targets.contains(&read),
                    _ => false,
                }
            });
            let order: Option<Vec<usize>> = pat[start..end]
                .iter()
                .map(|statement| {
                    let (local, _) = store(statement).unwrap();
                    let bound = b.locals.get(local)?;
                    targets.iter().position(|target| *target == bound)
                })
                .collect();
            if independent
                && let Some(order) = order
                && order.iter().collect::<FxHashSet<_>>().len() == order.len()
                && order.iter().enumerate().any(|(at, &from)| at != from)
            {
                let reordered = out.get_or_insert_with(|| cand.to_vec());
                for (at, &from) in order.iter().enumerate() {
                    reordered[start + at] = cand[start + from].clone();
                }
            }
        }
        start = end + 1;
    }
    match out {
        Some(reordered) => std::borrow::Cow::Owned(reordered),
        None => std::borrow::Cow::Borrowed(cand),
    }
}

/// `cand` with each `local t = v` the next statement reads once, and
/// nothing after, put in place of that read where it may be evaluated
/// there (`can_sink`); `None` where there is none. `v` is one value (no
/// call or `...` a store could spread).
fn fold_site_temps(t: &Target, cand: &[Statement]) -> Option<Vec<Statement>> {
    fn replace_read(value: &mut RValue, local: &RcLocal, with: &RValue) -> bool {
        if matches!(value, RValue::Local(read) if read == local) {
            *value = with.clone();
            return true;
        }
        if matches!(value, RValue::Closure(_)) {
            return false;
        }
        let mut done = false;
        value.visit_rvalues_mut(&mut |child| {
            done = replace_read(child, local, with);
            !done
        });
        done
    }
    let mut out = cand.to_vec();
    let mut folded = false;
    let mut k = 0;
    while k + 1 < out.len() {
        let temp = match &out[k] {
            Statement::Assign(declaration)
                if declaration.prefix
                    && !declaration.parallel
                    && let ([LValue::Local(local)], [value]) = (declaration.left.as_slice(), declaration.right.as_slice())
                    && !matches!(value, RValue::Call(_) | RValue::MethodCall(_) | RValue::VarArg(_) | RValue::Closure(_)) =>
            {
                Some((local.clone(), value.clone()))
            }
            _ => None,
        };
        if let Some((local, value)) = temp
            && matches!(out[k + 1], Statement::Assign(_) | Statement::Call(_) | Statement::MethodCall(_) | Statement::Return(_))
            && count_local_reads(&out[k + 1..], &local) == 1
            && crate::evaluation_order::can_sink(&out[k + 1], &local, &value, &|read| !t.captures.uncaptured(read))
        {
            let mut done = false;
            out[k + 1].visit_rvalues_mut(&mut |child| {
                done = replace_read(child, &local, &value);
                !done
            });
            if done {
                out.remove(k);
                folded = true;
                continue;
            }
        }
        k += 1;
    }
    folded.then_some(out)
}

/// `stmts` with each `return x` a store of `x` into `result`; `None` where a
/// `return` gives another number of values or is inside a loop.
fn returns_as_stores(stmts: &[Statement], result: &RcLocal) -> Option<Vec<Statement>> {
    stmts
        .iter()
        .map(|statement| match statement {
            Statement::Return(ret) => match ret.values.as_slice() {
                [value] => Some(Assign::new(vec![LValue::Local(result.clone())], vec![value.clone()]).into()),
                _ => None,
            },
            Statement::If(branch) => Some(
                If::new(
                    branch.condition.clone(),
                    Block(returns_as_stores(&branch.then_block.lock().0, result)?),
                    Block(returns_as_stores(&branch.else_block.lock().0, result)?),
                )
                .into(),
            ),
            other if statement_has_return(other) => None,
            other => Some(other.clone()),
        })
        .collect()
}

/// The most statements before the guard a copy holding it may start with
/// ([`guarded_tail`]).
const GUARDED_TAIL_LEAD: usize = 4;

/// For `stmts[i..]` = `P; if c then A; return x end; B; return x` (`P` a
/// few statements without an `if`, the same `x` last in the block, reading
/// nothing declared before it from `P` on): `P; if c then A else B end`,
/// the same control before that `return x`, and the return.
fn guarded_tail(stmts: &[Statement], i: usize) -> Option<(Vec<Statement>, Return)> {
    let at = (i..stmts.len().min(i + 1 + GUARDED_TAIL_LEAD)).find(|&at| matches!(stmts[at], Statement::If(_)))?;
    let Statement::If(branch) = &stmts[at] else { return None };
    let Some(Statement::Return(last)) = stmts.last() else { return None };
    if stmts.len() < at + 3 || !branch.else_block.lock().0.is_empty() {
        return None;
    }
    let then_block = branch.then_block.lock().0.clone();
    let Some((Statement::Return(guard), arm)) = then_block.split_last() else { return None };
    if guard.values.len() != last.values.len() || !guard.values.iter().zip(&last.values).all(|(a, b)| rvalue_exact_eq(a, b)) {
        return None;
    }
    let rest = stmts[at + 1..stmts.len() - 1].to_vec();
    let mut window = stmts[i..at].to_vec();
    window.push(If::new(branch.condition.clone(), Block(arm.to_vec()), Block(rest)).into());
    let mut declared = FxHashSet::default();
    collect_declared_locals(&window, &mut declared);
    if last.values.iter().any(|value| value.values_read().iter().any(|read| declared.contains(*read))) {
        return None;
    }
    Some((window, last.clone()))
}

/// A constructor of literal keys and `stable` values (`{}`, `{ minutes =
/// minutes }`): made anywhere, it reads what is the same there and runs
/// nothing, a fresh table no code holds yet. No list part: its items are
/// stored by a `SETLIST` of their own.
fn stable_table(value: &RValue, stable: &dyn Fn(&RValue) -> bool) -> bool {
    match value {
        RValue::Table(table) => table.0.iter().all(|(key, value)| {
            matches!(key, Some(RValue::Literal(_))) && (stable(value) || stable_table(value, stable))
        }),
        _ => false,
    }
}

/// The locals `local a, b` declares without values.
fn bare_declaration(statement: &Statement) -> Option<&[LValue]> {
    match statement {
        Statement::Assign(declaration)
            if declaration.prefix && declaration.right.is_empty() && declaration.left.iter().all(|left| matches!(left, LValue::Local(_))) =>
        {
            Some(&declaration.left)
        }
        _ => None,
    }
}

/// Match a private `local m = P and E; if m then T else return K end`
/// against its explicit P guard; all paths return, so m has no live-out scope.
fn unify_guarded_select(t: &Target, pat: &[Statement], cand: &[Statement], b: &mut Bindings) -> Result<(), ()> {
    let ([Statement::Assign(declaration), guard @ Statement::If(branch)], [Statement::If(site)]) = (pat, cand) else {
        return Err(());
    };
    let ([LValue::Local(local)], [RValue::Binary(select)]) = (declaration.left.as_slice(), declaration.right.as_slice()) else {
        return Err(());
    };
    if t.kind != TKind::Value || !t.single_valued || t.orphan.is_some()
        || !declaration.prefix || declaration.parallel || declaration.compound
        || select.operation != BinaryOperation::And || !t.locals.contains(local)
        || !matches!(&branch.condition, RValue::Local(read) if read == local)
        || !t.captures.unique_function_bodies() || !t.captures.uncaptured(local)
        || !t.captures.never_reassigned(local)
    { return Err(()); }
    if !charge_window(t, cand) || !t.search.spend(t.pat_nodes)
        || !value_leaf_shape(pat)
        || reads_local(&select.left, local) || reads_local(&select.right, local)
    { return Err(()); }
    let then = site.then_block.lock();
    let [Statement::Assign(site_declaration), site_guard @ Statement::If(site_branch)] = then.0.as_slice() else {
        return Err(());
    };
    let ([LValue::Local(site_local)], [site_value]) = (site_declaration.left.as_slice(), site_declaration.right.as_slice()) else {
        return Err(());
    };
    if !site_declaration.prefix || site_declaration.parallel || site_declaration.compound
        || !matches!(&site_branch.condition, RValue::Local(read) if read == site_local)
        || !t.captures.uncaptured(site_local) || !t.captures.never_reassigned(site_local)
        || reads_local(&site.condition, site_local) || reads_local(site_value, site_local)
    { return Err(()); }
    {
        let otherwise = branch.else_block.lock();
        if !matches!(otherwise.0.as_slice(), [Statement::Return(ret)] if matches!(ret.values.as_slice(), [RValue::Literal(_)])) {
            return Err(());
        }
    }
    let mut trial = b.clone();
    let ctx = t.ctx();
    unify_rvalue(&ctx, &select.left, &site.condition, &mut trial)?;
    let declaration = Statement::Assign(Assign { right: vec![select.right.as_ref().clone()], ..declaration.clone() });
    unify_assignment(t, &ctx, &declaration, site_declaration, true, &mut trial)?;
    unify_stmt(t, guard, site_guard, &mut trial)?;
    unify_block(t, &branch.else_block.lock().0, &site.else_block.lock().0, &mut trial)?;
    *b = trial;
    Ok(())
}

/// The site's local a `return l` of a pattern local already bound returns.
fn returned_local(statement: &Statement, b: &Bindings) -> Option<RcLocal> {
    match statement {
        Statement::Return(ret) => match ret.values.as_slice() {
            [RValue::Local(local)] => b.locals.get(local).cloned(),
            _ => None,
        },
        _ => None,
    }
}

/// For `return v` ending a block of `rest` and that, the position of
/// `local v = E` in `rest` and the `return E` it stands for where nothing
/// after it reads or writes `v` or returns.
fn returned_declaration(ret: &Return, rest: &[Statement]) -> Option<(usize, Statement)> {
    let [RValue::Local(returned)] = ret.values.as_slice() else { return None };
    let at = rest.iter().position(|statement| {
        matches!(statement, Statement::Assign(declaration) if declaration.prefix && matches!(declaration.left.as_slice(), [LValue::Local(local)] if local == returned))
    })?;
    let Statement::Assign(declaration) = &rest[at] else { unreachable!() };
    let after = &rest[at + 1..];
    if declaration.parallel || declaration.compound || declaration.right.len() != 1
        || local_queries::reads(after, returned) || local_queries::writes(after, returned) || block_has_return(after)
    {
        return None;
    }
    Some((at, Return::new(declaration.right.clone()).into()))
}

/// A pattern block that only returns the parameter `b` elides
/// ([`Bindings::elide`]).
fn is_elided_leaf(pat: &[Statement], b: &Bindings) -> bool {
    matches!(pat, [Statement::Return(ret)]
        if match ret.values.as_slice() {
            [RValue::Local(param)] => b.elide.as_ref() == Some(param),
            [RValue::Literal(Literal::Nil)] => b.elide_nil,
            _ => false,
        })
}

fn unify_stmt(t: &Target, p: &Statement, c: &Statement, b: &mut Bindings) -> Result<(), ()> {
    // The expression-level unifier only needs the binding-hole sets; build the
    // shared context once. `unify_block` (statement-level) still needs `t.kind`,
    // so it keeps taking `t`.
    let ctx = t.ctx();
    match (p, c) {
        (Statement::Assign(_) | Statement::Return(_), Statement::Assign(ca)) => unify_assignment(t, &ctx, p, ca, ca.prefix, b),
        (Statement::Call(pc), Statement::Call(cc)) => unify_call(&ctx, pc, cc, b),
        (Statement::MethodCall(pm), Statement::MethodCall(cm)) => unify_method(&ctx, pm, cm, b),
        // §8 guard-polarity flip. The call-site value lowering keeps a
        // guard's if/else in POSITIVE polarity (`if C then RESULT=early else
        // REST`), as a void copy keeps `if C then A elseif ...` where the
        // helper returned early (`if C then A; return end`), whereas `canon`
        // un-guards the callee body into the NEGATED form (`if not C then REST
        // else return early`). These are the exact Lua identity `if C then A else B ≡
        // if not C then B else A`. Try a DIRECT unify first (on a clone, so a
        // partial failure does not pollute `b`); on failure, retry with the
        // condition negated and the then/else branches swapped. P9: this is now
        // attempted for EVERY candidate condition — `negate_canon` realises the
        // inverse losslessly by structural `not`-wrap (NO De Morgan, NO `<`→`>=`),
        // and the pattern side is already wrapped the same way by `unguard`, so the
        // wrapped candidate condition unifies EXACTLY. Value-exact and NaN-safe for
        // all conditions; `cond_exact_invertible` (now always true) is kept as the
        // documented gate point.
        (Statement::If(pf), Statement::If(cf)) => {
            let mut bd = b.clone();
            let direct = unify_rvalue(&ctx, &pf.condition, &cf.condition, &mut bd)
                .and_then(|_| {
                    unify_block(t, &pf.then_block.lock().0, &cf.then_block.lock().0, &mut bd)
                })
                .and_then(|_| {
                    unify_block(t, &pf.else_block.lock().0, &cf.else_block.lock().0, &mut bd)
                });
            if direct.is_ok() {
                *b = bd;
                return Ok(());
            }
            if cond_exact_invertible(&cf.condition) {
                let mut bf = b.clone();
                let flipped = unify_rvalue(&ctx, &pf.condition, &negate_canon(cf.condition.clone()), &mut bf)
                    .and_then(|_| unify_block(t, &pf.then_block.lock().0, &cf.else_block.lock().0, &mut bf))
                    .and_then(|_| unify_block(t, &pf.else_block.lock().0, &cf.then_block.lock().0, &mut bf));
                if flipped.is_ok() {
                    *b = bf;
                    return Ok(());
                }
            }
            // The two conditions in one reduced form (`not (v and v.P == c)`
            // as `not v or v.P ~= c`, as SSA leaves a copy's): truthiness is
            // all a condition gives, and the reduction keeps it (NaN-safe).
            let reduced = pf.condition.clone().reduce_condition();
            let mut br = b.clone();
            let direct = unify_rvalue(&ctx, &reduced, &cf.condition.clone().reduce_condition(), &mut br)
                .and_then(|_| unify_block(t, &pf.then_block.lock().0, &cf.then_block.lock().0, &mut br))
                .and_then(|_| unify_block(t, &pf.else_block.lock().0, &cf.else_block.lock().0, &mut br));
            if direct.is_ok() {
                *b = br;
                return Ok(());
            }
            let negated = Unary::new(cf.condition.clone(), UnaryOperation::Not).reduce_condition();
            // Guards nested with one other arm (`if a then if b then S else
            // E end else E end`) the copy joined (`if not a or not b then E
            // else S end`): `a and b` reads them in the same order, and each
            // arm unifies with the site's one.
            if let Some((joined, inner, others)) = guard_chain(pf) {
                let joined = joined.reduce_condition();
                let site_condition = cf.condition.clone().reduce_condition();
                for (condition, then_block, else_block) in [(&site_condition, &cf.then_block, &cf.else_block), (&negated, &cf.else_block, &cf.then_block)] {
                    let mut bg = b.clone();
                    let joined_ok = unify_rvalue(&ctx, &joined, condition, &mut bg)
                        .and_then(|_| unify_block(t, &inner, &then_block.lock().0, &mut bg))
                        .and_then(|_| others.iter().try_for_each(|other| unify_block(t, other, &else_block.lock().0, &mut bg)));
                    if joined_ok.is_ok() {
                        *b = bg;
                        return Ok(());
                    }
                }
            }
            unify_rvalue(&ctx, &reduced, &negated, b)?;
            unify_block(t, &pf.then_block.lock().0, &cf.else_block.lock().0, b)?;
            unify_block(t, &pf.else_block.lock().0, &cf.then_block.lock().0, b)
        }
        (Statement::While(pw), Statement::While(cw)) => {
            unify_rvalue(&ctx, &pw.condition, &cw.condition, b)?;
            unify_block(t, &pw.block.lock().0, &cw.block.lock().0, b)
        }
        (Statement::Repeat(pr), Statement::Repeat(cr)) => {
            unify_rvalue(&ctx, &pr.condition, &cr.condition, b)?;
            unify_block(t, &pr.block.lock().0, &cr.block.lock().0, b)
        }
        (Statement::NumericFor(pn), Statement::NumericFor(cn)) => {
            unify_rvalue(&ctx, &pn.initial, &cn.initial, b)?;
            unify_rvalue(&ctx, &pn.limit, &cn.limit, b)?;
            unify_rvalue(&ctx, &pn.step, &cn.step, b)?;
            unify_local(&ctx, &pn.counter, &cn.counter, b)?;
            unify_block(t, &pn.block.lock().0, &cn.block.lock().0, b)
        }
        (Statement::GenericFor(pg), Statement::GenericFor(cg)) => {
            if pg.res_locals.len() != cg.res_locals.len() || pg.right.len() != cg.right.len() {
                return Err(());
            }
            for (pl, cl) in pg.res_locals.iter().zip(&cg.res_locals) {
                unify_local(&ctx, pl, cl, b)?;
            }
            for (pr, cr) in pg.right.iter().zip(&cg.right) {
                unify_rvalue(&ctx, pr, cr, b)?;
            }
            unify_block(t, &pg.block.lock().0, &cg.block.lock().0, b)
        }
        (Statement::Return(pr), Statement::Return(cr)) => match (pr.values.as_slice(), cr.values.as_slice()) {
            ([], []) => Ok(()),
            // A value helper's `return x` from inside its loop, which
            // `unflag_value_loop` gives back from the site's `r = x; flag =
            // false; break` (a site window has no `return` of its own).
            ([pattern], [site]) if t.loop_exit_at.is_some() || b.loop_exits => unify_returned_value(&ctx, pattern, site, b),
            // A copy returning the helper's value from the caller: the same
            // value, taken the same way.
            ([pattern], [site]) if b.returning => unify_rvalue(&ctx, pattern, site, b),
            _ => Err(()),
        },
        (Statement::Break(_), Statement::Break(_)) => Ok(()),
        (Statement::Continue(_), Statement::Continue(_)) => Ok(()),
        (Statement::SetList(ps), Statement::SetList(cs)) => {
            if ps.index != cs.index || ps.values.len() != cs.values.len() {
                return Err(());
            }
            unify_local(&ctx, &ps.object_local, &cs.object_local, b)?;
            for (x, y) in ps.values.iter().zip(&cs.values) {
                unify_rvalue(&ctx, x, y, b)?;
            }
            match (&ps.tail, &cs.tail) {
                (Some(x), Some(y)) => unify_rvalue(&ctx, x, y, b),
                (None, None) => Ok(()),
                _ => Err(()),
            }
        }
        _ => Err(()),
    }
}

/// [`unify_stmt`] of a pattern assignment or value `return` against the
/// assignment `ca`, read as a declaration when `prefix`, whatever its own
/// flag says: a site declaration can be unified as the store it stands for
/// without a copy (`match_declared_value`).
fn unify_assignment(t: &Target, ctx: &MatchCtx, p: &Statement, ca: &Assign, prefix: bool, b: &mut Bindings) -> Result<(), ()> {
    match p {
        Statement::Assign(pa) => {
            // `prefix` distinguishes a `local x = ...` declaration from a plain
            // `x = ...` reassignment — they are NOT interchangeable. Matching a
            // declaration against a reassignment (or vice versa) would erase a
            // write to a caller-visible local. An inlined copy preserves the
            // callee's `local`, so genuine matches keep equal prefixes.
            // `t[k] += v` evaluates `t` and `k` once, `t[k] = t[k] + v` twice.
            if pa.left.len() != ca.left.len()
                || pa.right.len() != ca.right.len()
                || pa.parallel != ca.parallel
                || pa.prefix != prefix
                || pa.compound != ca.compound
            {
                return Err(());
            }
            for (pl, cl) in pa.left.iter().zip(&ca.left) {
                unify_lvalue(ctx, pl, cl, b)?;
            }
            // A local function of the helper called and nothing else: a
            // shared closure there is no object any code sees.
            if let ([LValue::Local(binder)], [RValue::Closure(pattern)], [RValue::Closure(site)]) =
                (pa.left.as_slice(), pa.right.as_slice(), ca.right.as_slice())
                && t.private_closure(binder)
            {
                return unify_closure(ctx, pattern, site, true, b);
            }
            // A value the assignment takes one value of (every one but a last
            // spreading over more targets) is a call kept to one result or
            // not alike (`local ok = callback()` against `local ok = f()`).
            let spread = pa.left.len() > pa.right.len();
            for (index, (pr, cr)) in pa.right.iter().zip(&ca.right).enumerate() {
                if spread && index + 1 == pa.right.len() {
                    unify_rvalue(ctx, pr, cr, b)?;
                } else {
                    unify_returned_value(ctx, pr, cr, b)?;
                }
            }
            Ok(())
        }
        // Value target: the callee's `return X` was lowered to `RESULT = X` in
        // the inlined copy. Bind the single result local and unify the value.
        // The result-write leaf is always a PLAIN reassignment (`RESULT = X`):
        // `RESULT` is the init-less decl pinned by `result_decl` (prefix=true), and
        // LocalDeclarer's single-declaration invariant (local_declarations.rs) gives
        // each local exactly ONE prefix=true decl, so every in-region write to it is
        // prefix=false / parallel=false. A `local RESULT = X` redeclaration or a
        // parallel phi-copy here would change scope when spliced, so refuse it —
        // mirrors the sibling assignment arm's prefix/parallel equality and
        // `result_decl`'s own `prefix && !parallel` gate (F10a hardening).
        // A compound store (`r += x`) also reads `r`: never a leaf's store.
        Statement::Return(pr)
            if t.kind == TKind::Value
                && pr.values.len() == 1
                && ca.left.len() == 1
                && ca.right.len() == 1
                && !prefix
                && !ca.parallel
                && !ca.compound =>
        {
            let r = match &ca.left[0] {
                LValue::Local(r) => r,
                _ => return Err(()),
            };
            match &b.result {
                Some(prev) if prev == r => {}
                Some(_) => return Err(()), // two different result locals
                None => b.result = Some(r.clone()),
            }
            unify_returned_value(ctx, &pr.values[0], &ca.right[0], b)
        }
        _ => Err(()),
    }
}

/// The value a helper returns against the one its inlined copy stores into
/// the result local, which takes one value: a call leaf (P7-A) is the call
/// the store adjusts to one result, and a call the helper truncates
/// (`return (DeepCopy(t))`) the call such a store makes (`r = DeepCopy(v)`).
/// A caller taking more than one value of the site checks it apart
/// ([`hosted_spread`]).
fn unify_returned_value(ctx: &MatchCtx, pattern: &RValue, site: &RValue, b: &mut Bindings) -> Result<(), ()> {
    match (pattern, site) {
        (RValue::Call(x), RValue::Select(Select::Call(y))) | (RValue::Select(Select::Call(x)), RValue::Call(y)) => {
            unify_call(ctx, x, y, b)
        }
        (RValue::MethodCall(x), RValue::Select(Select::MethodCall(y)))
        | (RValue::Select(Select::MethodCall(x)), RValue::MethodCall(y)) => unify_method(ctx, x, y, b),
        (pattern, site) => unify_rvalue(ctx, pattern, site, b),
    }
}

pub(crate) fn unify_lvalue(
    ctx: &MatchCtx,
    p: &LValue,
    c: &LValue,
    b: &mut Bindings,
) -> Result<(), ()> {
    match (p, c) {
        (LValue::Local(pl), LValue::Local(cl)) => unify_local(ctx, pl, cl, b),
        (LValue::Global(a), LValue::Global(d)) => {
            if a == d {
                Ok(())
            } else {
                Err(())
            }
        }
        (LValue::Index(a), LValue::Index(d)) => {
            unify_rvalue(ctx, &a.left, &d.left, b)?;
            unify_rvalue(ctx, &a.right, &d.right, b)
        }
        _ => Err(()),
    }
}

/// An `if` whose then arm is one `if`, and so on (two at least): their
/// conditions joined by `and`, the innermost then arm, and every else arm.
fn guard_chain(branch: &If) -> Option<(RValue, Vec<Statement>, Vec<Vec<Statement>>)> {
    let mut conditions = vec![branch.condition.clone()];
    let mut others = vec![branch.else_block.lock().0.clone()];
    let mut inner = branch.then_block.lock().0.clone();
    while let [Statement::If(nested)] = inner.as_slice() {
        conditions.push(nested.condition.clone());
        others.push(nested.else_block.lock().0.clone());
        let next = nested.then_block.lock().0.clone();
        inner = next;
    }
    if conditions.len() < 2 {
        return None;
    }
    let last = conditions.pop().unwrap();
    let joined = conditions.into_iter().rev().fold(last, |right, left| RValue::Binary(Binary::new(left, right, BinaryOperation::And)));
    Some((joined, inner, others))
}

/// `x` of `x and true or false`, the truth of `x` as a boolean.
fn truth_select(value: &RValue) -> Option<&RValue> {
    let RValue::Binary(or) = value else { return None };
    let RValue::Binary(and) = or.left.as_ref() else { return None };
    (or.operation == BinaryOperation::Or
        && and.operation == BinaryOperation::And
        && matches!(and.right.as_ref(), RValue::Literal(Literal::Boolean(true)))
        && matches!(or.right.as_ref(), RValue::Literal(Literal::Boolean(false))))
    .then_some(and.left.as_ref())
}

/// Structural expression unifier. Treats `ctx.params` as bind-once holes
/// (mapping each callee parameter to one caller argument expression) and
/// `ctx.locals` as an injective callee-local renaming; everything else (globals,
/// literals bit for bit, operators, method/field names, upvalues by
/// `RcLocal` identity) must match EXACTLY — no commutativity, associativity, or
/// boolean rewriting. Shared by the statement de-inliner and the §7 expression
/// de-inliner (`crate::expr_deinline`).
pub(crate) fn unify_rvalue(
    ctx: &MatchCtx,
    p: &RValue,
    c: &RValue,
    b: &mut Bindings,
) -> Result<(), ()> {
    if let RValue::Local(pl) = p {
        if ctx.params.contains(pl) {
            if let Some(prev) = b.params.get(pl) {
                // Repeated occurrence: it must be the SAME value as the first bind
                // (NaN/sign-of-zero-exact, not derived `f64` eq), AND not an
                // identity-producing expression — two `{}`/closures are distinct
                // values, so sharing one across occurrences (emitting `f({})`
                // once) would diverge from the region's per-use construction.
                // Single-use params never reach here (they bind below).
                return if rvalue_exact_eq(prev, c) && !is_identity_producing(c) {
                    Ok(())
                } else {
                    Err(())
                };
            }
            // closures as arguments are refused (identity matching is unsound)
            if matches!(c, RValue::Closure(_)) {
                return Err(());
            }
            // Argument hoist-safety (side effects / value stability) is enforced
            // once, after unification, by the caller (`try_unify_site` for the
            // statement pass; the arg-safety gate for the expression pass).
            b.params.insert(pl.clone(), c.clone());
            return Ok(());
        }
        if ctx.locals.contains(pl) {
            return match c {
                RValue::Local(cl) => unify_local(ctx, pl, cl, b),
                _ => Err(()),
            };
        }
        // external / upvalue: must be the exact same local (pointer identity)
        return match c {
            RValue::Local(cl) if cl == pl => Ok(()),
            _ => Err(()),
        };
    }
    // A select on a bare parameter whose copy kept one arm: Luau folded it
    // for a constant truth (`flag and A or B` as `B`; as `A or B` for a
    // truthy one). The parameter takes that truth, the site's arm the
    // pattern's.
    if ctx.fold.is_some()
        && let Some((param, positive, then_arm, else_arm)) = parameter_select(p, ctx.params)
        && !matches!(c, RValue::Binary(or) if or.operation == BinaryOperation::Or
            && matches!(or.left.as_ref(), RValue::Binary(and) if and.operation == BinaryOperation::And))
    {
        let mut trial = b.clone();
        // An arm takes one value: a call there is the site's one-value call.
        let taken = if unify_returned_value(ctx, else_arm, c, &mut trial).is_ok() {
            false
        } else if let RValue::Binary(or) = c
            && or.operation == BinaryOperation::Or
            && {
                trial = b.clone();
                unify_returned_value(ctx, then_arm, &or.left, &mut trial).is_ok()
                    && unify_returned_value(ctx, else_arm, &or.right, &mut trial).is_ok()
            }
        {
            true
        } else {
            return Err(());
        };
        let truth = taken == positive;
        match trial.params.get(param) {
            Some(RValue::Literal(literal)) if crate::select_value::known_truthy(&RValue::Literal(literal.clone())) == truth => {}
            Some(_) => return Err(()),
            None => {
                trial.params.insert(param.clone(), RValue::Literal(if truth { Literal::Boolean(true) } else { Literal::Nil }));
                trial.truths.push(param.clone());
            }
        }
        trial.truth_folded = true;
        *b = trial;
        return Ok(());
    }
    // A negation the copy gives as its truth (`not (a and b and not c)`
    // as `(not a or not b or c) and true or false`): both in one reduced
    // form, which keeps the truth and the order operands are read in.
    match (p, c) {
        (RValue::Unary(not), site) if not.operation == UnaryOperation::Not && let Some(truth) = truth_select(site) => {
            return unify_rvalue(ctx, &p.clone().reduce_condition(), &truth.clone().reduce_condition(), b);
        }
        (pattern, RValue::Unary(not)) if not.operation == UnaryOperation::Not && let Some(truth) = truth_select(pattern) => {
            return unify_rvalue(ctx, &truth.clone().reduce_condition(), &c.clone().reduce_condition(), b);
        }
        _ => {}
    }
    // A value computed from parameters only, where the site has a number:
    // Luau folded it for constant arguments (`1 - k` as 0.5). The site's
    // number may be a call of a pure helper on constants a rebuild put
    // there (`frames(6)` for 0.1). The target proves the equation once
    // every parameter is bound.
    if let Some(helpers) = ctx.fold
        && !matches!(p, RValue::Literal(_))
        && let Some(value) = site_number(c, helpers)
        && fold::foldable(p, &|local| ctx.params.contains(local), helpers)
        && ctx.params.iter().any(|param| fold::reads(p, param) > 0)
    {
        b.equations.push((p.clone(), Literal::Number(value)));
        return Ok(());
    }
    // The same of a text the copy holds where the helper concatenates a
    // parameter with text of its own (`"Gold is not a number"`).
    if ctx.fold.is_some()
        && text_concat(p)
        && let RValue::Literal(text @ Literal::String(_)) = c
        && fold::foldable(p, &|local| ctx.params.contains(local), ctx.fold.unwrap())
        && ctx.params.iter().any(|param| fold::reads(p, param) > 0)
    {
        b.equations.push((p.clone(), text.clone()));
        return Ok(());
    }
    match (p, c) {
        (RValue::Global(a), RValue::Global(d)) => {
            if a == d {
                Ok(())
            } else {
                Err(())
            }
        }
        (RValue::Literal(a), RValue::Literal(d)) => {
            if a == d {
                Ok(())
            } else {
                Err(())
            }
        }
        (RValue::Index(a), RValue::Index(d)) => {
            unify_rvalue(ctx, &a.left, &d.left, b)?;
            unify_rvalue(ctx, &a.right, &d.right, b)
        }
        (RValue::Unary(a), RValue::Unary(d)) => {
            if a.operation == d.operation {
                unify_rvalue(ctx, &a.value, &d.value, b)
            } else {
                Err(())
            }
        }
        (RValue::Binary(a), RValue::Binary(d)) => {
            use BinaryOperation::*;
            let simple = |value: &RValue| matches!(value, RValue::Local(_) | RValue::Literal(_));
            if a.operation == d.operation {
                unify_rvalue(ctx, &a.left, &d.left, b)?;
                unify_rvalue(ctx, &a.right, &d.right, b)
            } else if matches!((a.operation, d.operation), (LessThan, GreaterThan) | (GreaterThan, LessThan)
                | (LessThanOrEqual, GreaterThanOrEqual) | (GreaterThanOrEqual, LessThanOrEqual))
                && [&a.left, &a.right, &d.left, &d.right].into_iter().all(|operand| simple(operand))
            {
                // `a < b` is `b > a`: Luau compares the same operands, and
                // reading locals and constants has no order.
                unify_rvalue(ctx, &a.left, &d.right, b)?;
                unify_rvalue(ctx, &a.right, &d.left, b)
            } else {
                Err(())
            }
        }
        // Luau `if c then a else b` EXPRESSION. Positional only — NO branch swap,
        // NO polarity flip (the §8 `cond_exact_invertible` flip is statement-only
        // and NaN-unsafe to reuse here). Required by the §7 expression de-inliner;
        // inert for the statement pass (its patterns are pre-reconstruct and never
        // contain an `IfExpression`).
        (RValue::IfExpression(a), RValue::IfExpression(d)) => {
            unify_rvalue(ctx, &a.condition, &d.condition, b)?;
            unify_rvalue(ctx, &a.then_value, &d.then_value, b)?;
            unify_rvalue(ctx, &a.else_value, &d.else_value, b)
        }
        (RValue::Call(a), RValue::Call(d)) => unify_call(ctx, a, d, b),
        (RValue::MethodCall(a), RValue::MethodCall(d)) => unify_method(ctx, a, d, b),
        (RValue::Table(a), RValue::Table(d)) => unify_table(ctx, a, d, b),
        (RValue::Closure(a), RValue::Closure(d)) => unify_closure(ctx, a, d, false, b),
        (RValue::VarArg(_), RValue::VarArg(_)) => Ok(()),
        (RValue::Select(a), RValue::Select(d)) => unify_select(ctx, a, d, b),
        _ => Err(()),
    }
}

/// The number a site value is for a constant-fold equation
/// ([`MatchCtx::fold`]): a number literal, or a call of a pure helper on
/// constants (it computes the number it folds to, and has no effect).
fn site_number(value: &RValue, helpers: &fold::PureHelpers) -> Option<f64> {
    match value {
        RValue::Literal(Literal::Number(number)) => Some(*number),
        RValue::Call(call) | RValue::Select(Select::Call(call))
            if matches!(call.value.as_ref(), RValue::Local(_)) && fold::foldable(value, &|_| false, helpers) =>
        {
            match fold::evaluate(value, &|_| None, helpers)? {
                fold::Value::Number(number) => Some(number),
                _ => None,
            }
        }
        _ => None,
    }
}

/// Match one nested closure constructor by bytecode provenance and captures.
///
/// Luau can instantiate the same child prototype at both the original helper
/// definition and an `-O2`-inlined call site. Those instances have different
/// AST pointers but execute the same bytecode. Matching the prototype id alone
/// would still be insufficient: a different capture mode or captured value can
/// change mutation/snapshot semantics. Requiring the ordered `Copy`/`Ref` list
/// to unify under the enclosing helper's parameter/local mapping supplies the
/// missing proof without recursively comparing large callback bodies.
fn unify_closure(
    ctx: &MatchCtx,
    pattern: &Closure,
    candidate: &Closure,
    // Both are bound to a local only ever called ([`Target::private_closures`]):
    // their identity is seen by no code.
    private: bool,
    bindings: &mut Bindings,
) -> Result<(), ()> {
    let same_function = Arc::ptr_eq(&pattern.function.0, &candidate.function.0);
    // A closure DUPCLOSURE loads is one object per constant of the loading
    // prototype (`Function::closure_constant`): the helper's own once the
    // call is rebuilt, the caller's for its inlined copy. Trading one for
    // the other is visible to `==` and to table keys, so neither side may
    // be such a closure; a NEWCLOSURE is a fresh object either way.
    let (pattern_proto, pattern_shared) = {
        let function = pattern.function.0.lock();
        (function.bytecode_proto_id, function.closure_constant.is_some())
    };
    let (candidate_proto, candidate_shared) = if same_function {
        (pattern_proto, pattern_shared)
    } else {
        let function = candidate.function.0.lock();
        (function.bytecode_proto_id, function.closure_constant.is_some())
    };
    if (pattern_shared || candidate_shared) && !private {
        return Err(());
    }
    if !same_function && (pattern_proto.is_none() || pattern_proto != candidate_proto) {
        return Err(());
    }

    if pattern.upvalues.len() != candidate.upvalues.len() {
        return Err(());
    }
    for (pattern_upvalue, candidate_upvalue) in pattern.upvalues.iter().zip(&candidate.upvalues) {
        let (pattern_local, candidate_local) = match (pattern_upvalue, candidate_upvalue) {
            (Upvalue::Copy(pattern), Upvalue::Copy(candidate))
            | (Upvalue::Ref(pattern), Upvalue::Ref(candidate)) => (pattern, candidate),
            // The helper's closure reaches an outer local through the
            // helper's own upvalue (`LCT_UPVAL`, a shared cell), its inlined
            // copy straight from the caller's register (`LCT_VAL`). The
            // helper captured that local when it was created, the copy when
            // it runs: the same value where nothing assigns the local after
            // its declaration.
            (Upvalue::Ref(pattern), Upvalue::Copy(candidate))
                if pattern == candidate
                    && !ctx.params.contains(pattern)
                    && !ctx.locals.contains(pattern)
                    && ctx.captures.is_some_and(|captures| captures.never_reassigned(pattern)) =>
            {
                (pattern, candidate)
            }
            _ => return Err(()),
        };
        unify_rvalue(
            ctx,
            &RValue::Local(pattern_local.clone()),
            &RValue::Local(candidate_local.clone()),
            bindings,
        )?;
    }
    Ok(())
}

/// A parameter holds one value. A call or `...` where all its values are
/// taken (a last argument or list item) passes more than one, which the call
/// to the helper would adjust away: `print("tag", produce())` is not
/// `helper(produce())` for a helper `print("tag", p)`.
fn spreads_into_parameter(ctx: &MatchCtx, pattern: Option<&RValue>, candidate: Option<&RValue>) -> bool {
    matches!(pattern, Some(RValue::Local(p)) if ctx.params.contains(p))
        && matches!(candidate, Some(RValue::Call(_) | RValue::MethodCall(_) | RValue::VarArg(_)))
}

pub(crate) fn unify_call(ctx: &MatchCtx, a: &Call, d: &Call, b: &mut Bindings) -> Result<(), ()> {
    if !a.same_execution(d) || a.arguments.len() != d.arguments.len()
        || spreads_into_parameter(ctx, a.arguments.last(), d.arguments.last()) {
        return Err(());
    }
    // A copy calling a builtin specialization folds, with constants where
    // the helper reads more: Luau saw no constants there (`math.pow(10,
    // id(2))`), and a rebuilt call passing them would fold the call away.
    let literal = |value: &RValue| matches!(value, RValue::Literal(_));
    if fold::specialization_folds(d) && d.arguments.iter().all(literal) && !a.arguments.iter().all(literal) {
        return Err(());
    }
    unify_rvalue(ctx, &a.value, &d.value, b)?;
    for (x, y) in a.arguments.iter().zip(&d.arguments) {
        unify_rvalue(ctx, x, y, b)?;
    }
    Ok(())
}

fn unify_method(
    ctx: &MatchCtx,
    a: &MethodCall,
    d: &MethodCall,
    b: &mut Bindings,
) -> Result<(), ()> {
    if a.method != d.method
        || a.arguments.len() != d.arguments.len()
        || spreads_into_parameter(ctx, a.arguments.last(), d.arguments.last())
    {
        return Err(());
    }
    unify_rvalue(ctx, &a.value, &d.value, b)?;
    for (x, y) in a.arguments.iter().zip(&d.arguments) {
        unify_rvalue(ctx, x, y, b)?;
    }
    Ok(())
}

fn unify_table(ctx: &MatchCtx, a: &Table, d: &Table, b: &mut Bindings) -> Result<(), ()> {
    fn last_item(table: &Table) -> Option<&RValue> {
        match table.0.last() {
            Some((None, value)) => Some(value),
            _ => None,
        }
    }
    if a.0.len() != d.0.len() || spreads_into_parameter(ctx, last_item(a), last_item(d)) {
        return Err(());
    }
    for ((ak, av), (dk, dv)) in a.0.iter().zip(&d.0) {
        match (ak, dk) {
            (Some(x), Some(y)) => unify_rvalue(ctx, x, y, b)?,
            (None, None) => {}
            _ => return Err(()),
        }
        unify_rvalue(ctx, av, dv, b)?;
    }
    crate::compatible_table_layouts(a, d).then_some(()).ok_or(())
}

fn unify_select(ctx: &MatchCtx, a: &Select, d: &Select, b: &mut Bindings) -> Result<(), ()> {
    match (a, d) {
        (Select::Call(x), Select::Call(y)) => unify_call(ctx, x, y, b),
        (Select::MethodCall(x), Select::MethodCall(y)) => unify_method(ctx, x, y, b),
        (Select::VarArg(_), Select::VarArg(_)) => Ok(()),
        _ => Err(()),
    }
}

pub(crate) fn unify_local(
    ctx: &MatchCtx,
    pl: &RcLocal,
    cl: &RcLocal,
    b: &mut Bindings,
) -> Result<(), ()> {
    if ctx.locals.contains(pl) {
        if let Some(prev) = b.locals.get(pl) {
            return if prev == cl { Ok(()) } else { Err(()) };
        }
        if let Some(other) = b.locals_rev.get(cl) {
            if other != pl {
                return Err(()); // injectivity
            }
        }
        b.locals.insert(pl.clone(), cl.clone());
        b.locals_rev.insert(cl.clone(), pl.clone());
        return Ok(());
    }
    // param-as-binder or external: identity
    if pl == cl { Ok(()) } else { Err(()) }
}

/// Structural equality for the correctness gates: literals bit for bit, and
/// closures by `Function` pointer identity only — two `{}`/closures are distinct values and must never
/// be treated as equal by structure. Use this anywhere a gate's soundness depends
/// on two reconstructed expressions being the SAME value (return-folding,
/// repeated-argument consistency, recorded-site agreement).
pub(crate) fn rvalue_exact_eq(a: &RValue, b: &RValue) -> bool {
    match (a, b) {
        (RValue::Local(x), RValue::Local(y)) => x == y,
        (RValue::Global(x), RValue::Global(y)) => x == y,
        (RValue::Literal(x), RValue::Literal(y)) => x == y,
        (RValue::VarArg(_), RValue::VarArg(_)) => true,
        (RValue::Unary(x), RValue::Unary(y)) => {
            x.operation == y.operation && rvalue_exact_eq(&x.value, &y.value)
        }
        (RValue::Binary(x), RValue::Binary(y)) => {
            x.operation == y.operation
                && rvalue_exact_eq(&x.left, &y.left)
                && rvalue_exact_eq(&x.right, &y.right)
        }
        (RValue::Index(x), RValue::Index(y)) => {
            rvalue_exact_eq(&x.left, &y.left) && rvalue_exact_eq(&x.right, &y.right)
        }
        (RValue::IfExpression(x), RValue::IfExpression(y)) => {
            rvalue_exact_eq(&x.condition, &y.condition)
                && rvalue_exact_eq(&x.then_value, &y.then_value)
                && rvalue_exact_eq(&x.else_value, &y.else_value)
        }
        (RValue::Call(x), RValue::Call(y)) => {
            x.same_execution(y) && call_exact_eq(&x.value, &x.arguments, &y.value, &y.arguments)
        }
        (RValue::MethodCall(x), RValue::MethodCall(y)) => {
            x.method == y.method && call_exact_eq(&x.value, &x.arguments, &y.value, &y.arguments)
        }
        (RValue::Table(x), RValue::Table(y)) => {
            crate::compatible_table_layouts(x, y) && x.0.len() == y.0.len()
                && x.0.iter().zip(&y.0).all(|((kx, vx), (ky, vy))| {
                    (match (kx, ky) {
                        (Some(kx), Some(ky)) => rvalue_exact_eq(kx, ky),
                        (None, None) => true,
                        _ => false,
                    }) && rvalue_exact_eq(vx, vy)
                })
        }
        // The same function capturing the same cells the same way.
        (RValue::Closure(x), RValue::Closure(y)) => {
            Arc::as_ptr(&x.function.0) == Arc::as_ptr(&y.function.0) && x.upvalues == y.upvalues
        }
        // Select wraps Call/MethodCall/VarArg: recurse so a closure argument
        // still compares by identity.
        (RValue::Select(x), RValue::Select(y)) => match (x, y) {
            (Select::Call(x), Select::Call(y)) => {
                x.same_execution(y) && call_exact_eq(&x.value, &x.arguments, &y.value, &y.arguments)
            }
            (Select::MethodCall(x), Select::MethodCall(y)) => {
                x.method == y.method
                    && call_exact_eq(&x.value, &x.arguments, &y.value, &y.arguments)
            }
            (Select::VarArg(_), Select::VarArg(_)) => true,
            _ => false,
        },
        _ => false,
    }
}

fn call_exact_eq(av: &RValue, aa: &[RValue], bv: &RValue, ba: &[RValue]) -> bool {
    rvalue_exact_eq(av, bv)
        && aa.len() == ba.len()
        && aa.iter().zip(ba).all(|(p, q)| rvalue_exact_eq(p, q))
}

/// An expression whose every evaluation yields a FRESH, distinct value: a table
/// constructor or a closure. Such an argument must never be shared across multiple
/// parameter occurrences — the inlined region built a separate value at each use,
/// whereas `f(arg)` constructs one and passes it to all of them (an identity
/// divergence). The condition of an `if-expr` is evaluated once, so only the
/// produced branch's identity matters.
fn is_identity_producing(rv: &RValue) -> bool {
    match rv {
        RValue::Table(_) | RValue::Closure(_) => true,
        RValue::IfExpression(e) => {
            is_identity_producing(&e.then_value) || is_identity_producing(&e.else_value)
        }
        _ => false,
    }
}

// ===================================================================
// Region detection + replacement
// ===================================================================

/// If `s` is the declaration `local f = function ... end` of one of our targets,
/// returns that target's index. Used to activate the target only for statements
/// in its lexical scope (after this point in the block, plus nested blocks /
/// closures defined here).
fn target_decl_index(
    s: &Statement,
    decl_map: &FxHashMap<RcLocal, std::ops::Range<usize>>,
    targets: &[Target],
) -> Option<std::ops::Range<usize>> {
    if let Statement::Assign(a) = s {
        if a.prefix
            && a.left.len() == 1
            && a.right.len() == 1
            && let LValue::Local(l) = &a.left[0]
            && let RValue::Closure(c) = &a.right[0]
            && let Some(range) = decl_map.get(l)
            && Arc::as_ptr(&c.function.0) == targets[range.start].func_ptr
        {
            return Some(range.clone());
        }
    }
    None
}

fn deinline_block(
    stmts: &mut Vec<Statement>,
    targets: &[Target],
    decl_map: &FxHashMap<RcLocal, std::ops::Range<usize>>,
    outer_active: &[usize],
    outer_continuation: &[&[Statement]],
    // Where this block sits, for the locals read after it.
    around: &Enclosing<'_>,
    current_func: Option<FnPtr>,
    is_func_tail: bool,
    is_func_body_top: bool,
    // Falling off the end of this block continues the loop around it (a
    // `while` or `for` body, or the last arm of one): `continue` there is a
    // jump to the end of the block.
    loop_tail: bool,
    newly: &mut Progress,
) {
    // 1. recurse into nested statement-blocks and into closure bodies first.
    //    A child block/closure only sees targets whose declaration lexically
    //    precedes it — `active` grows as we pass each declaration in THIS block.
    // A child block is in tail-control position when nothing of the function runs
    // after it: it belongs to the block's LAST statement of a tail block, or — at
    // any nesting depth, loop bodies included — the statements after it are exactly
    // one unconditional void `return` (modulo trivia): `if c then A end; return`
    // runs A and then leaves the function, so a `return` inside A is a local exit
    // and the guard ⇄ nest canon (`unguard`) is sound there. `break`/`continue`
    // do NOT qualify (they leave the loop, not the function).
    // Rewrites below this block and in it change what its windows hold.
    let splices_before = newly.splices;
    let mut child_tails = void_return_tails(stmts);
    if is_func_tail && let Some(last) = child_tails.last_mut() {
        *last = true;
    }
    let last_statement = stmts.iter().rposition(|statement| !is_match_trivia(statement));
    {
        // An `if`'s continuation is the statements after it, which the
        // recursion into the statements before them leaves as they are.
        let continuations = targets.iter().any(|target| target.cps_loop_return);
        let mut active: Vec<usize> = outer_active.to_vec();
        for j in 0..stmts.len() {
            let (head, rest) = stmts.split_at_mut(j + 1);
            let (before, current) = head.split_at_mut(j);
            let s = &mut current[0];
            // The blocks of `s` run before `rest`, after `before` declared
            // its locals.
            let (before, rest): (&[Statement], &[Statement]) = (before, rest);
            let nested = Enclosing::nested(around, before, rest);
            let continuation = if continuations && matches!(s, Statement::If(_)) {
                continuation_segments(rest, outer_continuation)
            } else {
                Vec::new()
            };
            let child_tail = child_tails[j];
            let arm_loop_tail = loop_tail && Some(j) == last_statement;
            match s {
                Statement::If(f) => {
                    for (arm, guard) in [(&f.then_block, Some(&f.condition)), (&f.else_block, None)] {
                        deinline_block(
                            &mut arm.lock().0,
                            targets,
                            decl_map,
                            &active,
                            &continuation,
                            &Enclosing { guard, ..nested },
                            current_func,
                            child_tail,
                            false,
                            arm_loop_tail,
                            newly,
                        );
                    }
                }
                Statement::While(w) => deinline_block(
                    &mut w.block.lock().0,
                    targets,
                    decl_map,
                    &active,
                    &[],
                    &Enclosing { looping: true, ..nested },
                    current_func,
                    false,
                    false,
                    true,
                    newly,
                ),
                // `continue` in a `repeat` body runs its `until` condition,
                // which may read locals the body declares.
                Statement::Repeat(r) => deinline_block(
                    &mut r.block.lock().0,
                    targets,
                    decl_map,
                    &active,
                    &[],
                    &Enclosing { looping: true, until: Some(&r.condition), ..nested },
                    current_func,
                    false,
                    false,
                    false,
                    newly,
                ),
                Statement::NumericFor(nf) => deinline_block(
                    &mut nf.block.lock().0,
                    targets,
                    decl_map,
                    &active,
                    &[],
                    &Enclosing { looping: true, vars: std::slice::from_ref(&nf.counter), ..nested },
                    current_func,
                    false,
                    false,
                    true,
                    newly,
                ),
                Statement::GenericFor(gf) => deinline_block(
                    &mut gf.block.lock().0,
                    targets,
                    decl_map,
                    &active,
                    &[],
                    &Enclosing { looping: true, vars: &gf.res_locals, ..nested },
                    current_func,
                    false,
                    false,
                    true,
                    newly,
                ),
                _ => {}
            }
            // closures can appear *anywhere* in a statement's rvalues (call/method
            // arguments, table values, ...), not just as a direct assign RHS — e.g.
            // `task.delay(8, function() ... end)` or `x:Connect(function() ... end)`.
            // A target in scope at the closure's definition is visible inside it
            // (as an upvalue), so we pass the current `active` set down.
            visit_stmt_rvalues_mut(s, &mut |rv| {
                recurse_into_closures(rv, targets, decl_map, &active, newly);
                true
            });
            if let Some(declared) = target_decl_index(s, decl_map, targets) {
                active.extend(declared);
            }
        }
    }

    // 2. scan this block left to right, activating each target after its decl.
    let mut active: Vec<usize> = outer_active.to_vec();
    // A position tries the focused active targets in priority order, and the
    // rest only where one of those matches (two matches refuse the site). Both
    // depend only on this function and the active set: compute them when the
    // set grows, not at every position.
    let revisit = newly.revisit.contains(&current_func);
    let keys = newly
        .priorities
        .entry(current_func)
        .or_insert_with(|| {
            let helpers: Vec<usize> = targets.iter().map(|target| target.func_ptr as usize).collect();
            crate::reconstruction_search::priority_keys(current_func.map(|p| p as usize), &helpers).map(std::rc::Rc::new)
        })
        .clone();
    // Evidence targets (E1) are tried only in evidence rounds, where they
    // come first and every other target is a rival: in a probe, in every
    // function holding copies of their helper; then only where the counts
    // agreed, the other ones still rivals as in the probe.
    let round = newly.evidence.clone();
    let lines = newly.lines.clone();
    let nested = newly.evidence_nested.clone();
    // A fold variant only where its helper's copies here refer to number
    // constants, which its equations need, or where a constant truth may
    // decide a select of its pattern.
    let copies_here = |i: usize| match &lines {
        Some(lines) if targets[i].fold.is_none()
            || targets[i].folds_truth
            || targets[i].proto.zip(lines.caller(current_func)).is_some_and(|(proto, caller)| lines.copies.constants_in_copies(Some(caller), proto)) =>
        {
            // A nested round tries a helper only where copies of it sit in
            // others' copies: elsewhere the tree is as the last probe saw it.
            match &nested {
                None => lines.copies(current_func, targets[i].proto),
                Some(pending) if lines.caller(current_func).zip(targets[i].proto)
                    .is_some_and(|(caller, helper)| pending.contains(&(caller as u32, helper as u32))) =>
                {
                    lines.copies_at_any_depth(current_func, targets[i].proto)
                }
                Some(_) => 0,
            }
        }
        _ => 0,
    };
    let admitted_here = |i: usize| match &round {
        EvidenceRound::Admit(admitted) => admitted.contains(&(current_func, targets[i].f_local.clone())),
        _ => false,
    };
    // An evidence round tries nothing in a function where no evidence
    // target may be tried, whichever targets are active.
    let tried_here = |i: usize| targets[i].evidence && match &round {
        EvidenceRound::Off => false,
        EvidenceRound::Probe => copies_here(i) > 0,
        EvidenceRound::Admit(_) => admitted_here(i),
    };
    if !matches!(round, EvidenceRound::Off) && !(0..targets.len()).any(tried_here) {
        return;
    }
    // `reconstruction_search::prioritize` of the focused targets: a stable
    // partition by the body's keys.
    let prioritize = |active: &[usize]| {
        let (mut focused, rivals): (Vec<usize>, Vec<usize>) = match &round {
            EvidenceRound::Off => active.iter().filter(|&&i| !targets[i].evidence).partition(|&&i| revisit || targets[i].focused),
            EvidenceRound::Probe => {
                let evidence: Vec<usize> = active.iter().copied().filter(|&i| targets[i].evidence && copies_here(i) > 0).collect();
                if evidence.is_empty() {
                    (Vec::new(), Vec::new())
                } else {
                    (evidence, active.iter().copied().filter(|&i| !targets[i].evidence).collect())
                }
            }
            EvidenceRound::Admit(_) => {
                let evidence: Vec<usize> = active.iter().copied().filter(|&i| targets[i].evidence && admitted_here(i)).collect();
                if evidence.is_empty() {
                    (Vec::new(), Vec::new())
                } else {
                    let rivals = active
                        .iter()
                        .copied()
                        .filter(|&i| !targets[i].evidence || (!admitted_here(i) && copies_here(i) > 0))
                        .collect();
                    (evidence, rivals)
                }
            }
        };
        if let Some(keys) = &keys {
            let (first, rest): (Vec<usize>, Vec<usize>) = focused.iter().partition(|&&i| keys[i]);
            focused = first;
            focused.extend(rest);
        }
        (focused, rivals)
    };
    let (mut ordered, mut rivals) = prioritize(&active);
    if matches!(round, EvidenceRound::Probe) {
        // The calls of the evidence helpers tried here already rebuilt in
        // this block: the count oracle counts them with the matches.
        let binders: FxHashSet<RcLocal> = targets
            .iter()
            .enumerate()
            .filter(|&(i, target)| target.evidence && copies_here(i) > 0)
            .map(|(_, target)| target.f_local.clone())
            .collect();
        if !binders.is_empty() {
            count_rebuilt_calls(stmts, &binders, current_func, &mut newly.rebuilt);
        }
    }
    // Whether line info shows copies in this function: only there may a
    // caller's declaration stand inside one.
    let holds_copies = lines.as_ref().is_some_and(|lines| {
        lines.caller(current_func).is_some_and(|caller| lines.copies.present.iter().any(|&(at, _)| at as usize == caller))
    });
    let mut i = 0;
    let mut anchor = 0;
    // Tail-liveness index, replacing the per-window O(N) `any_local_live` rescan
    // with an O(|set|) lookup. Built lazily on the first query (so target-free /
    // never-matching blocks pay nothing) and reused across positions; the driver
    // invalidates it after each splice, after which the next query rebuilds it.
    let mut last_occ = Liveness::new(around);
    // The canonical windows of this block ([`CanonCache`]): the canon of a
    // contiguous tail-window `stmts[start..start+w]` depends ONLY on the block,
    // not on which target requested it. Single-threaded (the serial tail), so
    // `Rc` is fine; the whole `deinline` pass never runs inside the parallel
    // region.
    let mut canon_cache = CanonCache::default();
    while i < stmts.len() {
        // The first statement at or after `i` that is not `Empty`: a cursor
        // that only moves forward between splices.
        if anchor < i {
            anchor = i;
        }
        while anchor < stmts.len() && matches!(stmts[anchor], Statement::Empty(_)) {
            anchor += 1;
        }
        let mut found = try_match_at(
            stmts,
            i,
            anchor,
            targets,
            &ordered,
            &rivals,
            newly,
            splices_before,
            current_func,
            is_func_tail,
            is_func_body_top,
            outer_continuation,
            loop_tail,
            &mut last_occ,
            &mut canon_cache,
        )
        .map(|hit| (hit, None));
        // A constant inferred from a branch's truth (`value` nil, as
        // `typeof(value) ~= "table"` holds) for a copy that is a whole `then`
        // arm of an `if` testing what an `if` of the helper tests: that `if`
        // is the helper's, run on the actual argument, and the copy is the
        // whole `if` (`assertSignalLike(value)`), not its arm with a guessed
        // argument (`if ... then assertSignalLike() end`).
        if let Some((hit, _)) = &found
            && let Some(inferred) = &hit.inferred
            && let Some(guard) = around.guard
            && stmts[..i].iter().all(is_match_trivia)
            && stmts[i + hit.consume..].iter().all(is_match_trivia)
            && targets.iter().filter(|t| t.f_local == hit.f_local).any(|t| tests_like(t, &t.pat, guard, inferred))
        {
            found = None;
        }
        // A caller's `local y = <literal>` (or `nil`) Luau set inside a copy,
        // where its register is written (`local h = 2166136302; local color
        // = nil; for ...` of `hashInt`, or the `0` loaded for `Vector3.new(x,
        // 0, hashInt(id, 7) % 1)` before the copy runs): the copy is tried
        // with the declaration before it, which moves there only with the
        // call. `y` is in scope from its declaration only, so nothing before
        // reads it. At a function body's top, a call that would be the rest of
        // the body passes the whole-body gate ([`match_void`]) only where line
        // info shows a copy of its helper there.
        if found.is_none()
            && holds_copies
            && let Some(at) = interleaved_declaration(stmts, i)
        {
            // Above the temps of the arguments the copy takes in too (`local
            // id = record.Id`): declarations right before it.
            let mut to = i;
            while to > 0 && i - to < 3 && is_initialized_declaration(&stmts[to - 1]) {
                to -= 1;
            }
            let declaration = stmts.remove(at);
            stmts.insert(to, declaration);
            last_occ.index = None;
            canon_cache.spliced(stmts, to, at + 1 - to, at + 1 - to);
            let next = (i + 1..stmts.len()).find(|&k| !matches!(stmts[k], Statement::Empty(_))).unwrap_or(stmts.len());
            let retried = try_match_at(
                stmts,
                i + 1,
                next,
                targets,
                &ordered,
                &rivals,
                newly,
                splices_before,
                current_func,
                is_func_tail,
                false,
                outer_continuation,
                loop_tail,
                &mut last_occ,
                &mut canon_cache,
            );
            let whole_body = |hit: &Hit| is_func_body_top && i == 0 && i + 1 + hit.consume >= stmts.len()
                && !lines.as_ref().is_some_and(|lines| lines.copies(current_func, hit.proto) > 0);
            match retried.filter(|hit| !whole_body(hit)) {
                Some(hit) if !(hit.evidence && matches!(round, EvidenceRound::Probe)) => {
                    // Right before the temps the call takes in, no higher.
                    let below = i - hit.absorbed.min(i - to);
                    if below > to {
                        let declaration = stmts.remove(to);
                        stmts.insert(below, declaration);
                        canon_cache.spliced(stmts, to, below + 1 - to, below + 1 - to);
                    }
                    i += 1;
                    anchor = next;
                    found = Some((hit, None));
                }
                other => {
                    let declaration = stmts.remove(to);
                    stmts.insert(at, declaration);
                    last_occ.index = None;
                    canon_cache.spliced(stmts, to, at + 1 - to, at + 1 - to);
                    if let Some(hit) = other {
                        newly.probed.entry((current_func, hit.f_local.clone())).or_insert((0, hit.proto)).0 += hit.shaped;
                        i += hit.consume + 1;
                        continue;
                    }
                }
            }
        }
        // Such declarations right before a copy whose argument temps are
        // above them (`local p = root; local list = { {1, 2} }; for _, key
        // in keys do p = p[key] ...`: an inlined caller evaluated its next
        // argument between them): the copy is tried with the declarations
        // above the temps, where they stay only with the call, right before
        // the temps the call takes in.
        // The last `inert` of them, fewest first: the temps may be such
        // declarations too (`report({ {1} }, { {2} })`). Only tables: an
        // inlined caller's literal argument takes no register.
        let table = |statement: &Statement| inert_declaration(statement)
            && matches!(statement, Statement::Assign(declaration) if matches!(declaration.right.as_slice(), [RValue::Table(_)]));
        let most = (1..=3usize.min(i.saturating_sub(1))).take_while(|&k| table(&stmts[i - k])).last().unwrap_or(0);
        let mut probed_past = None;
        for inert in 1..=most {
            // The temp right above them is an argument the copy reads.
            let read_temp = match &stmts[i - inert - 1] {
                Statement::Assign(temp) if is_initialized_declaration(&stmts[i - inert - 1]) => {
                    temp.left[0].as_local().is_some_and(|temp| block_reads_local(std::slice::from_ref(&stmts[i]), temp))
                }
                _ => false,
            };
            if found.is_some() || !holds_copies || !read_temp {
                continue;
            }
            let at = i - inert;
            let mut to = at;
            while to > 0 && at - to < 3 && is_initialized_declaration(&stmts[to - 1]) {
                to -= 1;
            }
            let moved: Vec<Statement> = stmts.drain(at..i).collect();
            stmts.splice(to..to, moved);
            last_occ.index = None;
            canon_cache.spliced(stmts, to, i - to, i - to);
            let retried = try_match_at(
                stmts,
                i,
                anchor,
                targets,
                &ordered,
                &rivals,
                newly,
                splices_before,
                current_func,
                is_func_tail,
                is_func_body_top,
                outer_continuation,
                loop_tail,
                &mut last_occ,
                &mut canon_cache,
            );
            // The temps end right before `i`; the declarations sit at `to`.
            let temps = at - to;
            match retried {
                Some(hit) if hit.absorbed > 0 && !(hit.evidence && matches!(round, EvidenceRound::Probe)) => {
                    let below = to + temps - hit.absorbed.min(temps);
                    if below > to {
                        let moved: Vec<Statement> = stmts.drain(to..to + inert).collect();
                        stmts.splice(below..below, moved);
                        canon_cache.spliced(stmts, to, i - to, i - to);
                    }
                    found = Some((hit, None));
                }
                other => {
                    let moved: Vec<Statement> = stmts.drain(to..to + inert).collect();
                    stmts.splice(at..at, moved);
                    last_occ.index = None;
                    canon_cache.spliced(stmts, to, i - to, i - to);
                    if let Some(hit) = other.filter(|hit| hit.absorbed > 0) {
                        newly.probed.entry((current_func, hit.f_local.clone())).or_insert((0, hit.proto)).0 += hit.shaped;
                        probed_past = Some(hit.consume);
                        break;
                    }
                }
            }
        }
        if let Some(consume) = probed_past {
            i += consume;
            continue;
        }
        // A helper's literal result the SSA declared further down (`local
        // size, cframe, depth = setupFlag(flags1)` whose `0.745` is declared
        // after the next copy): the declaration is tried right after the
        // copy, where it stays only with the call. Nothing between reads it.
        if found.is_none() && holds_copies {
            for (end, at) in distant_literal_results(stmts, i, &ordered, targets) {
                let declaration = stmts.remove(at);
                stmts.insert(end, declaration);
                last_occ.index = None;
                canon_cache.spliced(stmts, end, at + 1 - end, at + 1 - end);
                let retried = try_match_at(
                    stmts,
                    i,
                    anchor,
                    targets,
                    &ordered,
                    &rivals,
                    newly,
                    splices_before,
                    current_func,
                    is_func_tail,
                    is_func_body_top,
                    outer_continuation,
                    loop_tail,
                    &mut last_occ,
                    &mut canon_cache,
                );
                if let Some(hit) = retried
                    && !(hit.evidence && matches!(round, EvidenceRound::Probe))
                {
                    found = Some((hit, None));
                    break;
                }
                let declaration = stmts.remove(end);
                stmts.insert(at, declaration);
                last_occ.index = None;
                canon_cache.spliced(stmts, end, at + 1 - end, at + 1 - end);
            }
        }
        // Guards SSA joined: a copy's own may be the last ones (`if c and c ~=
        // nil and not p.seen[c]` of `addContentId` holding `addTarget`). The
        // `if` of those, with the block, matched alone, is the call inside
        // an `if` of the others: `if a and b then S end` is `if a then if b
        // then S end end`.
        if found.is_none() {
            for (outer, inner) in joined_guard_splits(&stmts[i]) {
                let window = [inner];
                let (mut liveness, mut cache) = (Liveness::default(), CanonCache::default());
                if let Some(hit) = try_match_at(
                    &window,
                    0,
                    0,
                    targets,
                    &ordered,
                    &rivals,
                    newly,
                    splices_before,
                    current_func,
                    false,
                    false,
                    &[],
                    false,
                    &mut liveness,
                    &mut cache,
                ) && hit.consume == 1
                    && hit.absorbed == 0
                    && hit.results.is_empty()
                    && hit.host.is_none()
                    && hit.tail_ret.is_none()
                    && !hit.returns_value
                {
                    found = Some((hit, Some(outer)));
                    break;
                }
            }
        }
        // A copy whose tail Luau's return duplicated into a guard (`if s then
        // set(s) return r end; set(nil) return r`, a void helper's copy
        // before the caller's `return r`): matched as `if s then set(s) else
        // set(nil) end`, the same control, the call followed by the return.
        let mut joined_tail: Option<Return> = None;
        if found.is_none()
            && holds_copies
            && let Some((window, tail)) = guarded_tail(stmts, i)
        {
            let (mut liveness, mut cache) = (Liveness::default(), CanonCache::default());
            if let Some(hit) = try_match_at(
                &window,
                0,
                0,
                targets,
                &ordered,
                &rivals,
                newly,
                splices_before,
                current_func,
                false,
                false,
                &[],
                false,
                &mut liveness,
                &mut cache,
            ) && hit.consume == window.len()
                && hit.absorbed == 0
                && hit.results.is_empty()
                && hit.host.is_none()
                && hit.tail_ret.is_none()
                && !hit.returns_value
            {
                found = Some((hit, None));
                joined_tail = Some(tail);
            }
        }
        if let Some((hit, guard)) = found {
            if hit.evidence && matches!(round, EvidenceRound::Probe) {
                // Counted, not rewritten: the oracle needs every count first.
                newly.probed.entry((current_func, hit.f_local.clone())).or_insert((0, hit.proto)).0 += hit.shaped;
                // The statement a copy's value is embedded in may open
                // another copy (`NormalizeAngle(a + NormalizeAngle(b - a) / 2)`).
                i += if hit.mode == "site_embedded" { hit.consume - 1 } else { hit.consume }.max(1);
                continue;
            }
            // Another copy may stand in the statement a rebuilt one stays in.
            let again = hit.evidence && hit.host.is_some() && matches!(round, EvidenceRound::Admit(_));
            let mut args = hit.args;
            fill_left_out(&mut args, hit.read_arity);
            let mut call = Call::new(RValue::Local(hit.f_local.clone()), args)
                .reconstructed(crate::call_origins::Kind::StatementDeinline);
            call.one_result = hit.single_valued;
            let stmt = match hit.host {
                Some(mut host) => {
                    if let Some((placeholder, wrap)) = &hit.placeholder {
                        let value = if *wrap { RValue::Select(Select::Call(call)) } else { RValue::Call(call) };
                        fill_placeholder(&mut host, placeholder, value);
                    }
                    select_prefix_calls(&mut host);
                    host
                }
                None if hit.returns_value => {
                    let mut values = hit.returned_before;
                    values.push(RValue::Call(call));
                    Statement::Return(Return::new(values))
                }
                None if hit.results.is_empty() => Statement::Call(call),
                None => Statement::Assign(Assign {
                    node_origin: Default::default(),
                    left: hit.results.into_iter().map(LValue::Local).collect(),
                    right: vec![RValue::Call(call)],
                    prefix: !hit.assign,
                    parallel: false,
                    compound: false,
                }),
            };
            // The call's `rebuilt` attribute is its marker: the formatter
            // prints the site comment wherever the call ends up.
            let mut replacement = vec![stmt];
            if let Some(ret) = hit.tail_ret {
                replacement.push(Statement::Return(Return { node_origin: Default::default(), values: vec![ret] }));
            }
            if let Some(guard) = guard {
                replacement = vec![If::new(guard, Block(replacement), Block::default()).into()];
            }
            let advance = replacement.len();
            // The absorbed argument temps and copies right before `i` go too.
            let start = i - hit.absorbed;
            let mut removed = i + hit.consume - start;
            if let Some(tail) = joined_tail {
                replacement.push(Statement::Return(tail));
                removed = stmts.len() - start;
            }
            // The call must leave every literal around it as Luau shares it.
            if current_func.is_some() {
                let (mut gone, mut new) = (Vec::new(), Vec::new());
                for statement in &stmts[start..start + removed] {
                    crate::literal_sharing::statement_locals(statement, &mut gone);
                }
                for statement in &replacement {
                    crate::literal_sharing::statement_locals(statement, &mut new);
                }
                let mut declared = FxHashSet::default();
                crate::literal_sharing::declared_locals(&replacement, &mut declared);
                if !crate::literal_sharing::admit(current_func, &gone, &new, &declared) {
                    if let Some(declared) = target_decl_index(&stmts[i], decl_map, targets) {
                        active.extend(declared);
                    }
                    i += 1;
                    continue;
                }
            }
            stmts.splice(start..start + removed, replacement);
            if !hit.mode.is_empty() {
                crate::telemetry::count(hit.mode, 1);
            }
            newly.binders.insert(hit.f_local);
            newly.splices += 1;
            newly.bodies.insert(current_func);
            i = if again { start } else { start + advance };
            // The block changed; drop the cached index so the next query rebuilds
            // it against the spliced `stmts`.
            last_occ.index = None;
            canon_cache.spliced(stmts, start, removed, advance);
            anchor = i;
        } else {
            // A target declared inside a matched window went with it and is never
            // activated; one reached here unmatched is in scope from here on.
            if let Some(declared) = target_decl_index(&stmts[i], decl_map, targets) {
                active.extend(declared);
                (ordered, rivals) = prioritize(&active);
            }
            i += 1;
        }
    }
}

#[cfg(test)]
pub(crate) fn stmt_rvalues_mut(s: &mut Statement) -> Vec<&mut RValue> {
    match s {
        Statement::Assign(a) => {
            let mut v: Vec<&mut RValue> = a.right.iter_mut().collect();
            for l in &mut a.left {
                if let LValue::Index(i) = l {
                    v.push(i.left.as_mut());
                    v.push(i.right.as_mut());
                }
            }
            v
        }
        Statement::Call(c) => {
            let mut v: Vec<&mut RValue> = vec![c.value.as_mut()];
            v.extend(c.arguments.iter_mut());
            v
        }
        Statement::MethodCall(m) => {
            let mut v: Vec<&mut RValue> = vec![m.value.as_mut()];
            v.extend(m.arguments.iter_mut());
            v
        }
        Statement::Return(r) => r.values.iter_mut().collect(),
        Statement::If(f) => vec![&mut f.condition],
        Statement::While(w) => vec![&mut w.condition],
        Statement::Repeat(r) => vec![&mut r.condition],
        Statement::NumericFor(nf) => vec![&mut nf.initial, &mut nf.limit, &mut nf.step],
        Statement::GenericFor(gf) => gf.right.iter_mut().collect(),
        Statement::SetList(sl) => {
            let mut v: Vec<&mut RValue> = sl.values.iter_mut().collect();
            if let Some(t) = &mut sl.tail {
                v.push(t);
            }
            v
        }
        _ => Vec::new(),
    }
}

pub(crate) fn stmt_rvalues(s: &Statement) -> Vec<&RValue> {
    match s {
        Statement::Assign(a) => {
            let mut v: Vec<&RValue> = a.right.iter().collect();
            for l in &a.left {
                if let LValue::Index(i) = l {
                    v.push(i.left.as_ref());
                    v.push(i.right.as_ref());
                }
            }
            v
        }
        Statement::Call(c) => {
            let mut v: Vec<&RValue> = vec![c.value.as_ref()];
            v.extend(c.arguments.iter());
            v
        }
        Statement::MethodCall(m) => {
            let mut v: Vec<&RValue> = vec![m.value.as_ref()];
            v.extend(m.arguments.iter());
            v
        }
        Statement::Return(r) => r.values.iter().collect(),
        Statement::If(f) => vec![&f.condition],
        Statement::While(w) => vec![&w.condition],
        Statement::Repeat(r) => vec![&r.condition],
        Statement::NumericFor(nf) => vec![&nf.initial, &nf.limit, &nf.step],
        Statement::GenericFor(gf) => gf.right.iter().collect(),
        Statement::SetList(sl) => {
            let mut v: Vec<&RValue> = sl.values.iter().collect();
            if let Some(t) = &sl.tail {
                v.push(t);
            }
            v
        }
        _ => Vec::new(),
    }
}

fn recurse_into_closures(
    rv: &mut RValue,
    targets: &[Target],
    decl_map: &FxHashMap<RcLocal, std::ops::Range<usize>>,
    active: &[usize],
    newly: &mut Progress,
) {
    match rv {
        RValue::Closure(c) => {
            let fp = Arc::as_ptr(&c.function.0);
            let active = function_scope(active, targets, fp, newly);
            let active = active.as_ref();
            let mut function = c.function.0.lock();
            let function = &mut *function;
            if let Some(lines) = &newly.lines {
                lines.protos.borrow_mut().insert(fp, function.bytecode_proto_id);
            }
            // A body no target's pattern is may be one copy whole (`function
            // M.open(x) return activate("Open", x) end`): no helper can come
            // back into it as its call.
            let pattern = targets.iter().any(|t| t.func_ptr == fp);
            deinline_block(
                &mut function.body.0,
                targets,
                decl_map,
                active,
                &[],
                &Enclosing::function(&function.parameters),
                Some(fp),
                true,
                pattern,
                false,
                newly,
            );
            scan_orphan_bodies(&function.orphans, targets, decl_map, active, newly);
        }
        RValue::Call(c) => {
            recurse_into_closures(c.value.as_mut(), targets, decl_map, active, newly);
            for a in &mut c.arguments {
                recurse_into_closures(a, targets, decl_map, active, newly);
            }
        }
        RValue::MethodCall(m) => {
            recurse_into_closures(m.value.as_mut(), targets, decl_map, active, newly);
            for a in &mut m.arguments {
                recurse_into_closures(a, targets, decl_map, active, newly);
            }
        }
        RValue::Index(i) => {
            recurse_into_closures(i.left.as_mut(), targets, decl_map, active, newly);
            recurse_into_closures(i.right.as_mut(), targets, decl_map, active, newly);
        }
        RValue::Unary(u) => {
            recurse_into_closures(u.value.as_mut(), targets, decl_map, active, newly)
        }
        RValue::Binary(b) => {
            recurse_into_closures(b.left.as_mut(), targets, decl_map, active, newly);
            recurse_into_closures(b.right.as_mut(), targets, decl_map, active, newly);
        }
        RValue::Table(t) => {
            for (k, v) in &mut t.0 {
                if let Some(k) = k {
                    recurse_into_closures(k, targets, decl_map, active, newly);
                }
                recurse_into_closures(v, targets, decl_map, active, newly);
            }
        }
        RValue::Select(Select::Call(c)) => {
            recurse_into_closures(c.value.as_mut(), targets, decl_map, active, newly);
            for a in &mut c.arguments {
                recurse_into_closures(a, targets, decl_map, active, newly);
            }
        }
        RValue::Select(Select::MethodCall(m)) => {
            recurse_into_closures(m.value.as_mut(), targets, decl_map, active, newly);
            for a in &mut m.arguments {
                recurse_into_closures(a, targets, decl_map, active, newly);
            }
        }
        RValue::IfExpression(e) => {
            recurse_into_closures(e.condition.as_mut(), targets, decl_map, active, newly);
            recurse_into_closures(e.then_value.as_mut(), targets, decl_map, active, newly);
            recurse_into_closures(e.else_value.as_mut(), targets, decl_map, active, newly);
        }
        _ => {}
    }
}

/// A matched width, what its unification found, and (Gap B arm-return form)
/// the tail return value to re-emit after the call.
struct Site {
    width: usize,
    unified: Unified,
    tail_ret: Option<RValue>,
}

/// Two widths matching with different calls make the site ambiguous, except
/// that a match inferring a constant argument ([`try_inferred_constant`])
/// yields to one that does not: the constant would have removed the code
/// the wider copy still has (`startFlipbook(nil)` is a prefix of
/// `startFlipbook(time)`).
fn record_site(
    site: &mut Option<Site>,
    ambiguous: &mut bool,
    w: usize,
    u: &Unified,
    tail_ret: Option<&RValue>,
) {
    let found = || Some(Site { width: w, unified: u.clone(), tail_ret: tail_ret.cloned() });
    match site {
        None => *site = found(),
        // Only inferred matches were seen, so only they made it ambiguous.
        Some(prev) if prev.unified.inferred.is_some() && u.inferred.is_none() => {
            *site = found();
            *ambiguous = false;
        }
        Some(prev) if prev.unified.inferred.is_none() && u.inferred.is_some() => {}
        Some(prev) => {
            let same_ret = match (prev.tail_ret.as_ref(), tail_ret) {
                (None, None) => true,
                (Some(a), Some(b)) => rvalue_exact_eq(a, b),
                _ => false,
            };
            if !args_vec_eq(&prev.unified.args, &u.args) || !same_ret || prev.unified.returned != u.returned {
                *ambiguous = true;
            }
        }
    }
}

/// Gap B: is the window `stmts[i..i+w]` a void callee inlined at the function's
/// value-returning tail? Returns the tail return value `RET` if so. Valid only
/// when the window is immediately followed by exactly `return RET` at the tail,
/// RET is a stable scalar, and every return inside the window is `return RET`.
fn value_tail_ret(stmts: &[Statement], i: usize, w: usize, is_func_tail: bool) -> Option<RValue> {
    if !is_func_tail || i + w != stmts.len().checked_sub(1)? {
        return None;
    }
    let ret = match &stmts[i + w] {
        Statement::Return(r) if r.values.len() == 1 => r.values[0].clone(),
        _ => return None,
    };
    if matches!(
        ret,
        RValue::Call(_) | RValue::MethodCall(_) | RValue::VarArg(_) | RValue::Select(_)
    ) || ret.has_side_effects()
    {
        return None;
    }
    let raw = &stmts[i..i + w];
    if !block_has_return(raw) {
        return None;
    }
    tail_ret_for_window(raw, ret)
}

/// Gap B, arm-return form: the window `stmts[i..i+w]` ENDS a tail block and every
/// path through it terminates with `return RET` (the structurer cloned the caller's
/// tail `return RET` into each arm of the callee's lifted guard `if`, so no single
/// `return RET` follows the window for `value_tail_ret` to find). Returns RET.
/// `rewrite_return_to_void` then yields the same void shape as the plain form and
/// the splice re-emits `return RET` after the call — sound because the window
/// never falls through (`block_always_returns`), so `f(args); return RET` runs
/// exactly the paths the window did.
fn arm_tail_ret(stmts: &[Statement], i: usize, w: usize, is_func_tail: bool) -> Option<RValue> {
    if !is_func_tail || i + w != stmts.len() {
        return None;
    }
    let raw = &stmts[i..i + w];
    // The window must end in a branch (a bare trailing `return RET` window is the
    // plain form's job, and a non-branching window has nothing to lift).
    if !matches!(
        raw.iter().rev().find(|s| !is_match_trivia(s)),
        Some(Statement::If(_))
    ) || !block_always_returns(raw)
    {
        return None;
    }
    let ret = first_return_value(raw)?;
    if matches!(
        ret,
        RValue::Call(_) | RValue::MethodCall(_) | RValue::VarArg(_) | RValue::Select(_)
    ) || ret.has_side_effects()
    {
        return None;
    }
    tail_ret_for_window(raw, ret)
}

/// Shared Gap B gate: every return in `raw` is exactly `return RET`, and RET reads
/// no local the window writes (early-path vs tail-path value would differ).
fn tail_ret_for_window(raw: &[Statement], ret: RValue) -> Option<RValue> {
    if !all_returns_are(raw, &ret) {
        return None;
    }
    let mut written: FxHashSet<RcLocal> = FxHashSet::default();
    collect_written(raw, &mut written);
    for r in ret.values_read() {
        if written.contains(r) {
            return None;
        }
    }
    Some(ret)
}

/// The single value of the first one-value `return` in `stmts` (nested blocks
/// included, source order), if any.
fn first_return_value(stmts: &[Statement]) -> Option<RValue> {
    for s in stmts {
        match s {
            Statement::Return(r) if r.values.len() == 1 => return Some(r.values[0].clone()),
            Statement::Return(_) => return None,
            Statement::If(f) => {
                if let Some(v) = first_return_value(&f.then_block.lock().0) {
                    return Some(v);
                }
                if let Some(v) = first_return_value(&f.else_block.lock().0) {
                    return Some(v);
                }
            }
            Statement::While(w) => {
                if let Some(v) = first_return_value(&w.block.lock().0) {
                    return Some(v);
                }
            }
            Statement::Repeat(r) => {
                if let Some(v) = first_return_value(&r.block.lock().0) {
                    return Some(v);
                }
            }
            Statement::NumericFor(nf) => {
                if let Some(v) = first_return_value(&nf.block.lock().0) {
                    return Some(v);
                }
            }
            Statement::GenericFor(gf) => {
                if let Some(v) = first_return_value(&gf.block.lock().0) {
                    return Some(v);
                }
            }
            _ => {}
        }
    }
    None
}

/// Control never falls off the end of `stmts`: its last effective statement is a
/// `return`, or an `if` whose BOTH arms always return.
fn block_always_returns(stmts: &[Statement]) -> bool {
    match stmts.iter().rev().find(|s| !is_match_trivia(s)) {
        Some(Statement::Return(_)) => true,
        Some(Statement::If(f)) => {
            block_always_returns(&f.then_block.lock().0)
                && block_always_returns(&f.else_block.lock().0)
        }
        _ => false,
    }
}

fn all_returns_are(stmts: &[Statement], ret: &RValue) -> bool {
    stmts.iter().all(|s| match s {
        Statement::Return(r) => r.values.len() == 1 && rvalue_exact_eq(&r.values[0], ret),
        Statement::If(f) => {
            all_returns_are(&f.then_block.lock().0, ret)
                && all_returns_are(&f.else_block.lock().0, ret)
        }
        Statement::While(w) => all_returns_are(&w.block.lock().0, ret),
        Statement::Repeat(r) => all_returns_are(&r.block.lock().0, ret),
        Statement::NumericFor(nf) => all_returns_are(&nf.block.lock().0, ret),
        Statement::GenericFor(gf) => all_returns_are(&gf.block.lock().0, ret),
        _ => true,
    })
}

fn rewrite_return_to_void(stmts: &[Statement], ret: &RValue) -> Vec<Statement> {
    stmts
        .iter()
        .map(|s| match s {
            Statement::Return(r) if r.values.len() == 1 && rvalue_exact_eq(&r.values[0], ret) => {
                Statement::Return(Return::default())
            }
            Statement::If(f) => Statement::If(If::new(
                f.condition.clone(),
                Block(rewrite_return_to_void(&f.then_block.lock().0, ret)),
                Block(rewrite_return_to_void(&f.else_block.lock().0, ret)),
            )),
            Statement::While(w) => Statement::While(While::new(
                w.condition.clone(),
                Block(rewrite_return_to_void(&w.block.lock().0, ret)),
            )),
            Statement::Repeat(r) => Statement::Repeat(Repeat::new(
                r.condition.clone(),
                Block(rewrite_return_to_void(&r.block.lock().0, ret)),
            )),
            Statement::NumericFor(nf) => Statement::NumericFor(Box::new(NumericFor {
                initial: nf.initial.clone(),
                limit: nf.limit.clone(),
                step: nf.step.clone(),
                counter: nf.counter.clone(),
                block: Arc::new(Mutex::new(Block(rewrite_return_to_void(
                    &nf.block.lock().0,
                    ret,
                )))),
            })),
            Statement::GenericFor(gf) => Statement::GenericFor(GenericFor {
                res_locals: gf.res_locals.clone(),
                right: gf.right.clone(),
                block: Arc::new(Mutex::new(Block(rewrite_return_to_void(
                    &gf.block.lock().0,
                    ret,
                )))),
                origin: gf.origin,
            }),
            other => other.clone(),
        })
        .collect()
}

struct Hit {
    f_local: RcLocal,
    consume: usize, // statements to replace, starting at i
    args: Vec<RValue>,
    /// The locals the call declares: none emits `f(args)`, else `local results = f(args)`.
    results: Vec<RcLocal>,
    /// Gap B (arm-return form): the consumed window ended the block with EVERY
    /// path `return RET`; the splice re-emits `return RET` after the call.
    tail_ret: Option<RValue>,
    /// The statement that uses the value, with the call already in its place
    /// (`match_embedded_value`); emitted instead of a result declaration.
    host: Option<Statement>,
    /// The parameter a constant argument was inferred for.
    inferred: Option<RcLocal>,
    /// The results are locals the caller already has, stored into by the
    /// call (`r = f(args)`), not declared by it.
    assign: bool,
    /// Statements right before `i` the call takes in: argument temps and
    /// written-parameter copies ([`absorb_arguments`]).
    absorbed: usize,
    /// [`Unified::written`] and [`Unified::first_moved`], for
    /// [`absorb_arguments`].
    written: Vec<usize>,
    first_moved: Option<usize>,
    /// Matched by a discard target ([`Target::discarded`]).
    discarded: bool,
    /// The call's value is the caller's return value: `return f(args)`
    /// ([`match_returned_value`]).
    returns_value: bool,
    /// The values the caller's `return` gives before the call's
    /// (`return p, f(args)`).
    returned_before: Vec<RValue>,
    /// Where `host` holds the call: the read of this local, and whether the
    /// call keeps one result there (`(f(args))`). The call is built once the
    /// arguments are known: the temps right before the statement may still
    /// go into it ([`match_hosted_value`], [`absorb_arguments`]).
    placeholder: Option<(RcLocal, bool)>,
    /// The site shape a new result mode found, for telemetry (`""` for the
    /// others).
    mode: &'static str,
    /// [`Target::single_valued`] of the helper called.
    single_valued: bool,
    /// Where the last statement covered stays with the call in it
    /// (`host`), the nodes of its code the helper's body stands for, the
    /// arguments not counted; `None` where every statement covered goes
    /// ([`Hit::extent`]).
    partial: Option<usize>,
    /// [`Target::evidence`] and [`Target::proto`] of the target matched.
    evidence: bool,
    proto: Option<usize>,
    /// For an evidence target's copy evaluated in place: the values of its
    /// statement shaped as the helper's value, all of which a probe counts
    /// (rounds rebuild one per statement at a time).
    shaped: usize,
    /// [`Target::read_arity`] of the helper.
    read_arity: usize,
    /// Where `host` holds the call ([`match_embedded_value`]): every value
    /// it evaluates before the call is a literal, a constant import or a
    /// local no other code writes, so an argument's expression may move into
    /// the call past them ([`absorb_arguments`]).
    host_inert: bool,
}

impl Hit {
    /// A call of `t` replacing `consume` statements, declaring `results`,
    /// with the arguments unification found.
    fn call(t: &Target, consume: usize, u: Unified, results: Vec<RcLocal>) -> Hit {
        Hit {
            f_local: t.f_local.clone(),
            consume,
            args: u.args,
            results,
            tail_ret: None,
            host: None,
            inferred: u.inferred,
            assign: false,
            absorbed: 0,
            written: u.written,
            first_moved: u.first_moved,
            discarded: false,
            returns_value: false,
            returned_before: Vec::new(),
            placeholder: None,
            mode: "",
            single_valued: t.single_valued,
            host_inert: false,
            partial: None,
            evidence: t.evidence,
            proto: t.proto,
            shaped: 1,
            read_arity: t.read_arity(),
        }
    }

    /// The statements the call replaces, the absorbed ones included.
    fn covered(&self) -> usize {
        self.absorbed + self.consume
    }

    /// How much of the site the call stands for: the statements it covers,
    /// then, where the last of them stays with the call in it, how much of
    /// that statement (a whole one counting as more than any part).
    fn extent(&self) -> (usize, usize) {
        (self.covered(), self.partial.unwrap_or(usize::MAX))
    }
}

fn try_match_at(
    stmts: &[Statement],
    i: usize,
    // The first statement at or after `i` that is not `Empty` (`stmts.len()`
    // if none).
    anchor: usize,
    targets: &[Target],
    // The targets in scope here, in `reconstruction_search` priority order.
    ordered: &[usize],
    // The other targets in scope: consulted only where an `ordered` one matches.
    rivals: &[usize],
    // Receives the helpers of a site refused because two of them match
    // (`contested`) and where a target's own matcher found one (`found`).
    progress: &mut Progress,
    // `progress.splices` before this block's subtree was scanned.
    splices_before: usize,
    current_func: Option<FnPtr>,
    is_func_tail: bool,
    is_func_body_top: bool,
    outer_continuation: &[&[Statement]],
    loop_tail: bool,
    last_occ: &mut Liveness,
    canon_cache: &mut CanonCache,
) -> Option<Hit> {
    if ordered.is_empty() {
        return None; // no targets in scope here — nothing to match (skip the scan)
    }
    // Fresh per-position: `stmts` mutates on each splice, so absolute (start, w)
    // keys from a prior position no longer describe the same window content.
    canon_cache.clear();
    dprof::inc(&dprof::MATCH_CALLS, 1);
    crate::telemetry::count("match_calls", 1);
    let _mt = dprof::T::new(&dprof::MATCH_US);
    // Cheap O(1) prefilter anchor: the first non-`Empty` statement at/after `i`.
    // Every candidate window is `canon`'d before unification, and `canon` drops
    // leading `Empty`s while preserving the first surviving statement's variant,
    // so a Void target can only match here if its `pat[0]` shares this variant.
    // This skips the expensive canon()/unify window scan for the (position,
    // target) pairs the unifier would reject on the very first statement — the
    // large majority, since ~16 targets are active per position but typically
    // only one matches the anchor's variant. (Void only: Value targets keep their
    // existing `result_decl(stmts[i])` gate, and a Value pattern's `pat[0]` may be
    // a leaf `return X` unified against an `Assign`, so the variant check would be
    // unsound there.)
    let anchor_stmt = stmts.get(anchor);
    let anchor_disc = anchor_stmt.map(std::mem::discriminant);
    // Second prefilter dimension: the fixed-name anchor of that first statement
    // (method / global-call name). Computed once per position; compared to each
    // candidate target's `pat0_anchor_key`. Same sound domain as `pat0_kind`.
    let anchor_key = anchor_stmt.and_then(stmt_anchor_key);
    let anchor_is_if = matches!(anchor_stmt, Some(Statement::If(_)));
    let block = stmts.as_ptr() as usize;
    let found_at = &mut progress.found;
    let rescan = progress.rescan.as_ref().filter(|_| progress.splices == splices_before);
    let tried_everywhere = rescan.is_some_and(|rescan| rescan.everywhere.contains(&current_func));
    let assign_kind = std::mem::discriminant(&Statement::Assign(Assign::new(Vec::new(), Vec::new())));
    // only targets whose local function is in scope here (declared earlier, in a
    // visible block) are candidates — emitting a call to an out-of-scope local
    // would be invalid.
    // One target's attempt at this position; `Err` when the fuel ran out.
    let mut attempt = |ti: usize| -> Result<Option<Hit>, ()> {
        let t = &targets[ti];
        if current_func == Some(t.func_ptr) {
            return Ok(None); // never match a function against its own definition body
        }
        if t.pat.is_empty() {
            return Ok(None);
        }
        // O(1) variant prefilter: the first non-`Empty` statement at `i` must share
        // `pat[0]`'s variant. Applies to Void targets and to `AtPrefix` Value
        // targets (whose `pat[0]` is the leading callee-prefix `Assign`, which
        // `canon` preserves). NOT to `AtResultDecl` Value targets — their `pat[0]`
        // may be a leaf `return X` unified against an `Assign`, so the variant
        // check would be unsound there.
        // Partial evaluation can remove a leading branch or a proved scalar
        // concat snapshot, leaving its following statement first at the site.
        let head_may_vanish = t.specializable
            && (matches!(t.pat[0], Statement::If(_)) || leading_scalar_snapshot(&t.pat).is_some());
        let use_disc = !head_may_vanish
            && (t.kind == TKind::Void || (t.kind == TKind::Value && t.value_anchor == ValueAnchor::AtPrefix));
        // Canon may fuse a site's select `if` into the assignment a pattern
        // starts with (N5).
        let fused_head = anchor_is_if && t.pat0_kind == assign_kind;
        // Name prefilter (same targets as the variant check): when BOTH the position
        // and the pattern have a fixed-name head anchor and they differ, the exact
        // unify of `pat[0]` would fail — skip without entering the window scan.
        let filtered = use_disc
            && ((anchor_disc != Some(t.pat0_kind) && !fused_head)
                || matches!((anchor_key, t.pat0_anchor_key), (Some(ak), Some(tk)) if ak != tk));
        // A specialized copy of the value alone may be in a statement of any
        // kind ([`specialized_host`]).
        let hosted_only = filtered && specialized_host(t).is_some();
        if filtered && !hosted_only {
            return Ok(None); // first-statement variant cannot match this pattern
        }
        // One unit per width the non-allocating length check scans; the deep
        // canon/unify work is charged where it happens (`charge_unify`).
        if !t.search.spend(t.pat_spine_len.saturating_add(2)) { return Err(()); }
        let seen_without_site = rescan.is_some_and(|rescan| {
            // A late target was not tried before the assignment phase.
            (rescan.tried[ti] || (tried_everywhere && !t.late()))
                && !rescan.with_closure[ti]
                && !rescan.found.contains(&(block, i, ti))
        });
        // A late target waits for the assignment phase.
        if t.late() && !t.assigns {
            return Ok(None);
        }
        // Where line info shows none of the helper's code, a match is code
        // written out, not a copy (honesty, part b).
        if t.lines.as_ref().is_some_and(|lines| lines.absent(current_func, t.proto)) {
            return Ok(None);
        }
        // A function's whole body may be one call where line info shows a
        // copy of the helper in it: Luau inlines no function into one it is
        // inlined in, so no helper comes back into the other as its call.
        let is_func_body_top = is_func_body_top && !t.lines.as_ref().is_some_and(|lines| lines.copies(current_func, t.proto) > 0);
        let mut hit = if seen_without_site {
            None
        } else if t.hosted_only || hosted_only {
            match_hosted_value(stmts, i, anchor, t, canon_cache, current_func)
        } else { match (t.kind, t.value_anchor) {
            (TKind::Void, _) => match_void(
                stmts,
                i,
                t,
                is_func_tail,
                is_func_body_top,
                outer_continuation,
                loop_tail,
                last_occ,
                canon_cache,
                current_func,
            ),
            (TKind::Value, _) if t.loop_exit_at.is_some() => {
                match_value_loop(stmts, i, t, is_func_body_top, last_occ, current_func)
                    .or_else(|| match_own_local_loop(stmts, i, t, is_func_body_top, last_occ, current_func))
            }
            (TKind::Value, ValueAnchor::AtResultDecl) => {
                match_value(stmts, i, t, is_func_body_top, last_occ, canon_cache, current_func)
                    .or_else(|| match_returned_value(stmts, i, t, is_func_body_top, last_occ, canon_cache, current_func))
            }
            (TKind::Value, ValueAnchor::AtPrefix) => {
                match_value_prefixed(stmts, i, t, current_func, is_func_body_top, last_occ)
                    .or_else(|| match_returned_value(stmts, i, t, is_func_body_top, last_occ, canon_cache, current_func))
                    .or_else(|| {
                        // A specialized copy may have folded the prefix away.
                        (!narrow_prefix(&t.pat) || may_specialize(t))
                            .then(|| match_value(stmts, i, t, is_func_body_top, last_occ, canon_cache, current_func))
                            .flatten()
                    })
            }
        } };
        if hit.is_some() {
            found_at.insert((block, i, ti));
        }
        // A value stored into a local the caller already has.
        if hit.is_none() && t.assigns && t.kind == TKind::Value && !t.hosted_only && assign_head_may_match(t, anchor_stmt, anchor_key) {
            hit = match_assigned_value(stmts, i, t, is_func_body_top, last_occ, canon_cache, current_func);
        }
        // A copy evaluated in place, after the store of a whole value above,
        // which takes in the temps Luau made for its arguments.
        if hit.is_none() && !seen_without_site && !t.hosted_only && !hosted_only && t.kind == TKind::Value && t.loop_exit_at.is_none() {
            hit = match_hosted_value(stmts, i, anchor, t, canon_cache, current_func);
            if hit.is_some() {
                found_at.insert((block, i, ti));
            }
        }
        let hit = hit.filter(|hit| !hit.inferred.as_ref().is_some_and(|param| continues_pruned_branch(t, param, stmts, i + hit.consume)));
        let hit = hit.filter(|hit| {
            let covered = if hit.host.is_some() { anchor..anchor + 1 } else { i..i + hit.consume };
            !written_elsewhere(stmts.get(covered).unwrap_or_default(), t.own_lines)
        });
        let hit = hit.map(|hit| host_returned_cell(stmts, i, hit, t, current_func).unwrap_or_else(|hit| hit));
        // A wrapper's copy is a plain call of the local it wraps; one a
        // de-inliner rebuilt is no copy of it.
        let hit = hit.filter(|hit| {
            !t.evidence
                || wrapped_callee(&t.pat).is_none_or(|callee| !holds_rebuilt_call(&stmts[i..(i + hit.consume).min(stmts.len())], callee))
        });
        // Every value of the statement a copy evaluated in place stands in
        // that may be another copy: the count oracle counts them all.
        let hit = hit.map(|mut hit| {
            if t.evidence && hit.host.is_some() && let (Some(pattern), Some(statement)) = (&t.hosted, stmts.get(anchor)) {
                let shaped = std::cell::Cell::new(0);
                holds_shape(statement, &|value| {
                    if value_kind(value) == value_kind(pattern) && {
                        let mut bindings = Bindings::default();
                        unify_returned_value(&t.ctx(), pattern, value, &mut bindings).is_ok()
                            && resolve_equations(t, &mut bindings, current_func).is_ok()
                    } {
                        shaped.set(shaped.get() + 1);
                    }
                    false
                });
                hit.shaped = shaped.get().max(1);
            }
            hit
        });
        Ok(hit.and_then(|hit| absorb_arguments(stmts, i, t, Hit { discarded: t.discarded, ..hit }, last_occ, is_func_body_top)))
    };
    // Where several helpers match, the one standing for the most code wins
    // ([`Hit::extent`]): each rebuild is exact, and a smaller one would leave
    // the rest pasted (`cancel()` matches only the first statement of
    // `purchase(nil)`; `flag(x)` only one operand of the `key(p, data)` a
    // whole value is a copy of). Two of the same extent are ambiguous:
    // refuse.
    fn offer(found: &mut Option<Hit>, tied: &mut Vec<RcLocal>, hit: Hit) {
        match found {
            // A value helper and its discard variant over the same
            // statements are one call either way, not rivals: the value
            // form, which keeps a result the site reads, wins. Of two
            // versions of one body ([`HelperCache::earlier`]), the one
            // standing for more.
            Some(best) if best.covered() == hit.covered() && best.f_local == hit.f_local => {
                if (best.discarded && !hit.discarded) || (best.discarded == hit.discarded && hit.extent() > best.extent()) {
                    *found = Some(hit);
                }
            }
            Some(best) if best.extent() > hit.extent() => {}
            Some(best) if best.extent() == hit.extent() => tied.push(hit.f_local),
            _ => {
                tied.clear();
                *found = Some(hit);
            }
        }
    }
    let mut found: Option<Hit> = None;
    let mut tied: Vec<RcLocal> = Vec::new();
    for &ti in ordered {
        let Ok(hit) = attempt(ti) else { return None };
        if let Some(h) = hit {
            offer(&mut found, &mut tied, h);
        }
    }
    // A target outside this iteration's focus cannot match anew, but where a
    // focused one matches, it may still cover more or make the site ambiguous.
    if found.is_some() {
        for &ti in rivals {
            match attempt(ti) {
                Ok(None) => {}
                Ok(Some(rival)) => offer(&mut found, &mut tied, rival),
                Err(()) => return None,
            }
        }
    }
    if !tied.is_empty() {
        progress.contested.extend(tied);
        progress.contested.extend(found.map(|best| best.f_local));
        return refused("ambiguous");
    }
    // A width or target skipped for fuel may have been a competing match.
    if ordered.iter().chain(rivals).next().is_some_and(|&ti| targets[ti].search.exhausted()) {
        return None;
    }
    found
}

fn match_void(
    stmts: &[Statement],
    i: usize,
    t: &Target,
    is_func_tail: bool,
    is_func_body_top: bool,
    outer_continuation: &[&[Statement]],
    // Falling off the end of `stmts` continues the enclosing loop.
    loop_tail: bool,
    last_occ: &mut Liveness,
    canon_cache: &mut CanonCache,
    current_func: Option<FnPtr>,
) -> Option<Hit> {
    let kc = t.pat.len();
    // The window starts with the body; the argument temps and the copies of
    // written parameters before it are taken in afterwards
    // (`absorb_arguments`).
    let start = i;
    if head_refused(t, &stmts[start..]) {
        return None;
    }
    // F2: an effective-count ceiling (trivia don't consume the budget) so a nested
    // candidate region carrying 2+ interposed `Empty`s is still reachable. The
    // ceiling is the pattern's tail-spine length (guard-form expansion of every
    // tail `if`, see `tail_spine_len`) plus one for a site-only trailing `return`.
    // A constant argument can remove a branch or a proved concat snapshot
    // (Tier B), so a specializable helper's copy may be shorter than its
    // body, or longer where the branch it takes spreads its statements.
    let spread = if t.specializable { statements_spread(&t.pat) } else { 0 };
    let max_w = raw_width_for_effective(stmts, start, (t.pat_spine_len + 1).max(spread));
    let mut site: Option<Site> = None;
    let mut ambiguous = false;
    let min_w = if t.specializable { 1 } else { kc };
    // The canon length and return scan of each width, one statement at a time.
    let mut grown = WindowGrowth::new(stmts, start, min_w);
    for w in min_w..=max_w {
        dprof::inc(&dprof::WIDTH_ITERS, 1);
        crate::telemetry::count("width_candidates", 1);
        let raw = &stmts[start..start + w];
        let (top_len, has_return) = grown.extend_to(stmts, start + w);
        // Never replace a function's ENTIRE top-level body with a single call:
        // the ambiguous thin-wrapper case (`B(x)=A(x)`).
        if is_func_body_top && i == 0 && start + w == stmts.len() {
            continue;
        }
        if w < kc || top_len < kc {
            let shorter = may_specialize(t)
                && top_len < kc
                && top_len >= t.specialized_floor
                && !(has_return && !(is_func_tail && start + w == stmts.len()));
            if shorter {
                let plain = canon_window(canon_cache, t, stmts, start, w);
                if charge_unify(t, &plain)
                    && let Some(u) = try_unify_specialized_site(t, &plain, current_func)
                    && !tail_has_live(last_occ, stmts, i, start + w, &u.callee_locals)
                {
                    record_site(&mut site, &mut ambiguous, w, &u, None);
                }
            }
            continue;
        }
        // Longer only where a constant shows in the copy: one inferred from
        // a branch's truth alone takes an arm (`if p >= 50 then` of a copy
        // whose argument is `p >= 50`).
        if top_len > kc && top_len <= spread && !has_return {
            let plain = canon_window(canon_cache, t, stmts, start, w);
            if charge_unify(t, &plain)
                && let Some(u) = try_unify_specialized_site(t, &plain, current_func)
                && u.inferred.is_none()
                && !tail_has_live(last_occ, stmts, i, start + w, &u.callee_locals)
            {
                record_site(&mut site, &mut ambiguous, w, &u, None);
            }
        }
        // Attempt 1 — plain canon, with tail-safety for consuming a caller return.
        // The canon length rejects most widths before any window is built.
        if top_len == kc {
            let plain_blocked = has_return && !(is_func_tail && start + w == stmts.len());
            if !plain_blocked && plain_kinds_may_match(t, raw) {
                let plain = canon_window(canon_cache, t, stmts, start, w);
                if let Some(u) = try_unify_site_any(t, &plain, current_func) {
                    // every callee-temp must be dead after the consumed window, else
                    // a later use would reference a now-removed declaration.
                    if !tail_has_live(last_occ, stmts, i, start + w, &u.callee_locals) {
                        record_site(&mut site, &mut ambiguous, w, &u, None);
                    }
                }
            }
            // Tier C/CPS: a return from inside an inlined loop becomes a loop
            // guard followed by a cloned caller continuation.  Verify the clone
            // against the actual suffix before replacing only the helper prefix.
            if t.cps_loop_return && (start + w < stmts.len() || !outer_continuation.is_empty()) {
                let plain = canon_window(canon_cache, t, stmts, start, w);
                let continuation = semantic_continuation(&stmts[start + w..], outer_continuation);
                if let Some(u) = try_unify_cps_site(t, raw, &plain, &continuation, current_func) {
                    let live = tail_has_live(last_occ, stmts, i, start + w, &u.callee_locals);
                    if !live {
                        record_site(&mut site, &mut ambiguous, w, &u, None);
                    }
                }
            }
        }
        // Attempt 4 — a loop return inlined where code follows it: the
        // structurer lowers it to a flag and a `break` (`unflag_loop_exits`).
        if t.cps_loop_return
            && let Some((unflagged, flags)) = unflag_loop_exits(raw)
            && canon_top_len(&unflagged, true) == kc
            && charge_window(t, &unflagged)
        {
            let folded = canon_recurse(canon_top(&unflagged, true), true);
            if let Some(u) = try_unify_site_any(t, &folded, current_func) {
                let mut dead = |set: &FxHashSet<RcLocal>| !tail_has_live(last_occ, stmts, i, start + w, set);
                if dead(&u.callee_locals) && dead(&flags) {
                    record_site(&mut site, &mut ambiguous, w, &u, None);
                }
            }
        }
        // Attempt 2 (Gap B) — void callee inlined at a value-returning caller's
        // tail, its void early-returns lowered to the caller's tail `return RET`.
        // (A helper returning its locals has no early return.)
        if t.returns.is_empty()
            && let Some(ret) = value_tail_ret(stmts, start, w, is_func_tail)
        {
            let rewritten = rewrite_return_to_void(raw, &ret);
            if canon_top_len(&rewritten, true) == kc && charge_window(t, &rewritten) {
                let folded = canon_recurse(canon_top(&rewritten, true), true);
                if let Some(u) = try_unify_site_any(t, &folded, current_func) {
                    if !tail_has_live(last_occ, stmts, i, start + w, &u.callee_locals) {
                        record_site(&mut site, &mut ambiguous, w, &u, None);
                    }
                }
            }
        }
        // Attempt 3 (Gap B, arm-return form) — same lowering, but the caller's
        // tail `return RET` was cloned into every arm of the window's final `if`
        // and nothing follows the window. Re-emit `return RET` after the call.
        if t.returns.is_empty()
            && let Some(ret) = arm_tail_ret(stmts, start, w, is_func_tail)
        {
            let rewritten = rewrite_return_to_void(raw, &ret);
            if canon_top_len(&rewritten, true) == kc && charge_window(t, &rewritten) {
                let folded = canon_recurse(canon_top(&rewritten, true), true);
                if let Some(u) = try_unify_site_any(t, &folded, current_func) {
                    if !tail_has_live(last_occ, stmts, i, start + w, &u.callee_locals) {
                        record_site(&mut site, &mut ambiguous, w, &u, Some(&ret));
                    }
                }
            }
        }
        // Attempt 5 — the window ends a loop body: the helper's `return`, a
        // jump to the end of its copy, is the loop's `continue` there.
        if loop_tail
            && stmts[start + w..].iter().all(is_match_trivia)
            && continues_as_returns_shape(raw)
            && let Some(returning) = continues_as_returns(raw)
            && canon_top_len(&returning, true) == kc
            && charge_window(t, &returning)
        {
            let folded = canon_recurse(canon_top(&returning, true), true);
            if let Some(u) = try_unify_site_any(t, &folded, current_func)
                && !tail_has_live(last_occ, stmts, i, start + w, &u.callee_locals)
            {
                record_site(&mut site, &mut ambiguous, w, &u, None);
            }
        }
    }
    if ambiguous {
        return None;
    }
    let Some(site) = site else {
        return match_assigned_results(stmts, start, t, is_func_body_top, last_occ, current_func);
    };
    // Results nothing reads after the call are left out (`local a = f()`,
    // not `local a, _ = f()`); the call still computes them.
    let mut results = site.unified.returned.clone();
    while results.len() > 1
        && !tail_has_live(last_occ, stmts, start, start + site.width, &FxHashSet::from_iter([results.last().unwrap().clone()]))
    {
        results.pop();
    }
    Some(Hit { tail_ret: site.tail_ret, ..Hit::call(t, (start - i) + site.width, site.unified, results) })
}

/// A helper returning several values whose results go into locals the
/// caller already has: `v19, v18 = perpBasis(v)`, or `v6 = perpBasis(v)`,
/// whose copy still evaluates the values nothing takes into dead locals.
/// The copy stores each result taken where the declared form declares it:
/// read as declarations, those stores unify as that form. Rebuilt as
/// `r1, ..., rk = f(args)`, the results taken first and the dead rest
/// dropped. A local taking a result is read nowhere in the window before
/// its store and captured by no closure, so nothing sees it change before
/// the call returns.
fn match_assigned_results(
    stmts: &[Statement],
    start: usize,
    t: &Target,
    is_func_body_top: bool,
    last_occ: &mut Liveness,
    current_func: Option<FnPtr>,
) -> Option<Hit> {
    if t.returns.is_empty() {
        return None;
    }
    let kc = t.pat.len();
    let max_w = raw_width_for_effective(stmts, start, t.pat_spine_len + 1);
    let mut found = None;
    for w in kc..=max_w {
        if is_func_body_top && start == 0 && start + w == stmts.len() {
            continue;
        }
        let raw = &stmts[start..start + w];
        if canon_top_len(raw, true) != kc || block_has_return(raw) {
            continue;
        }
        let mut declared = FxHashSet::default();
        collect_declared_locals(raw, &mut declared);
        let mut taken: Vec<(usize, RcLocal)> = Vec::new();
        let window: Vec<Statement> = raw
            .iter()
            .enumerate()
            .map(|(at, statement)| match statement {
                Statement::Assign(store)
                    if !store.prefix
                        && !store.parallel
                        && !store.compound
                        && let ([LValue::Local(local)], [_]) = (store.left.as_slice(), store.right.as_slice())
                        && !declared.contains(local)
                        && !taken.iter().any(|(_, other)| other == local) =>
                {
                    taken.push((at, local.clone()));
                    Assign { prefix: true, ..store.clone() }.into()
                }
                other => other.clone(),
            })
            .collect();
        if taken.is_empty() || !charge_window(t, &window) {
            continue;
        }
        let window = canon_recurse(canon_top(&window, true), true);
        let Some(u) = try_unify_site_any(t, &window, current_func) else { continue };
        let assigned = u.returned.iter().take_while(|result| taken.iter().any(|(_, local)| local == *result)).count();
        let honest = assigned == taken.len()
            && taken.iter().all(|(at, local)| {
                t.captures.uncaptured(local)
                    && !block_reads_local(&raw[..*at], local)
                    && !matches!(&raw[*at], Statement::Assign(store) if reads_local(&store.right[0], local))
            })
            && !tail_has_live(last_occ, stmts, start, start + w, &u.returned[assigned..].iter().cloned().collect())
            && !tail_has_live(last_occ, stmts, start, start + w, &u.callee_locals);
        if !honest {
            continue;
        }
        if found.is_some() {
            return None;
        }
        let results = u.returned[..assigned].to_vec();
        found = Some(Hit { assign: true, ..Hit::call(t, w, u, results) });
    }
    found
}

/// Whether [`continues_as_returns`] gives a body, read without copying one:
/// most loop bodies have no `continue`.
fn continues_as_returns_shape(stmts: &[Statement]) -> bool {
    fn walk(stmts: &[Statement], found: &mut bool) -> bool {
        stmts.iter().all(|statement| match statement {
            Statement::Continue(_) => {
                *found = true;
                true
            }
            Statement::Break(_) | Statement::Return(_) | Statement::Goto(_) | Statement::Label(_) => false,
            Statement::If(branch) => walk(&branch.then_block.lock().0, found) && walk(&branch.else_block.lock().0, found),
            other => !statement_has_return(other),
        })
    }
    let mut found = false;
    let shaped = walk(stmts, &mut found) && found;
    debug_assert_eq!(shaped, continues_as_returns(stmts).is_some());
    shaped
}

/// [`canon_top_len`] (tail position) and [`block_has_return`] of the window
/// `stmts[start..end]` as `end` grows, one statement at a time instead of
/// rescanning every width. The canon length is the count of real
/// statements, less a trailing void return (N1), or up to the first
/// foldable guard with an effective statement after it (N3).
struct WindowGrowth {
    start: usize,
    end: usize,
    real: usize,
    last_void: bool,
    first_guard: Option<usize>,
    has_return: bool,
    /// The last real statement, and the one before it (E1,
    /// [`distributes_return`]).
    last: Option<usize>,
    before_last: Option<usize>,
}

impl WindowGrowth {
    fn new(stmts: &[Statement], start: usize, width: usize) -> Self {
        let mut grown = Self {
            start,
            end: start,
            real: 0,
            last_void: false,
            first_guard: None,
            has_return: false,
            last: None,
            before_last: None,
        };
        // A block shorter than the narrowest width has no window to grow.
        grown.extend_to(stmts, (start + width.saturating_sub(1)).min(stmts.len()));
        grown
    }

    /// The canon length and whether a return is in the window ending at `end`.
    fn extend_to(&mut self, stmts: &[Statement], end: usize) -> (usize, bool) {
        for (k, statement) in stmts[self.end..end].iter().enumerate() {
            self.has_return |= statement_has_return(statement);
            if is_match_trivia(statement) {
                continue;
            }
            if self.first_guard.is_none() && is_foldable_guard(statement) {
                self.first_guard = Some(self.real);
            }
            self.last_void = matches!(statement, Statement::Return(r) if r.values.is_empty());
            self.real += 1;
            self.before_last = self.last;
            self.last = Some(self.end + k);
        }
        self.end = self.end.max(end);
        let effective = self.real - usize::from(self.last_void);
        let distributed = !self.last_void
            && matches!((self.before_last, self.last), (Some(before), Some(last))
                if matches!(&stmts[before], Statement::If(f) if distributes_return(f, std::slice::from_ref(&stmts[last]))));
        let len = match self.first_guard {
            Some(guard) if guard + 1 < effective => guard + 1,
            _ if distributed => effective - 1,
            _ => effective,
        };
        debug_assert_eq!(len, canon_top_len(&stmts[self.start..end], true));
        debug_assert_eq!(self.has_return, block_has_return(&stmts[self.start..end]));
        (len, self.has_return)
    }
}

/// Whether `stmts` create a closure, at any depth.
fn block_has_closure(stmts: &[Statement]) -> bool {
    stmts.iter().any(|statement| {
        let mut found = false;
        statement.traverse_rvalues_ref(&mut |value| found |= matches!(value, RValue::Closure(_)));
        found
            || match statement {
                Statement::If(branch) => {
                    block_has_closure(&branch.then_block.lock().0) || block_has_closure(&branch.else_block.lock().0)
                }
                Statement::While(node) => block_has_closure(&node.block.lock().0),
                Statement::Repeat(node) => block_has_closure(&node.block.lock().0),
                Statement::NumericFor(node) => block_has_closure(&node.block.lock().0),
                Statement::GenericFor(node) => block_has_closure(&node.block.lock().0),
                _ => false,
            }
    })
}

/// `stmts`, the end of a loop body, with each `continue` of that loop a
/// void `return`: what it was in the helper whose copy ends the body. `None`
/// when it has none, or leaves another way (`break`, `return`).
fn continues_as_returns(stmts: &[Statement]) -> Option<Vec<Statement>> {
    fn rewrite(stmts: &[Statement], found: &mut bool) -> Option<Vec<Statement>> {
        stmts
            .iter()
            .map(|statement| match statement {
                Statement::Continue(_) => {
                    *found = true;
                    Some(Statement::Return(Return::default()))
                }
                Statement::Break(_) | Statement::Return(_) | Statement::Goto(_) | Statement::Label(_) => None,
                Statement::If(branch) => Some(
                    If::new(
                        branch.condition.clone(),
                        Block(rewrite(&branch.then_block.lock().0, found)?),
                        Block(rewrite(&branch.else_block.lock().0, found)?),
                    )
                    .into(),
                ),
                // A nested loop's own `continue` and `break` stay its own.
                other if statement_has_return(other) => None,
                other => Some(other.clone()),
            })
            .collect()
    }
    let mut found = false;
    let rewritten = rewrite(stmts, &mut found)?;
    found.then_some(rewritten)
}

/// A value-returning callee inlines as `local RESULT; <region writing RESULT>`.
/// `stmts[i]` must be the (init-less) `local RESULT` declaration; the region that
/// follows it computes RESULT on every path. We match the value pattern (whose
/// leaves are `return X`) against that region (whose leaves are `RESULT = X`).
fn match_value(
    stmts: &[Statement],
    i: usize,
    t: &Target,
    is_func_body_top: bool,
    last_occ: &mut Liveness,
    canon_cache: &mut CanonCache,
    current_func: Option<FnPtr>,
) -> Option<Hit> {
    let Some(r) = result_decl(&stmts[i]) else {
        return match_declared_value(stmts, i, i, t, is_func_body_top, last_occ, current_func, &SitePrefix::new(&[]));
    };
    let kc = t.pat.len();
    let body_start = i + 1;
    // F2: effective-count ceiling (interposed trivia don't consume the budget).
    let max_w = raw_width_for_effective(stmts, body_start, t.pat_raw_len + 1);
    let mut site: Option<Site> = None;
    let mut ambiguous = false;
    // A copy Luau specialized may be shorter than the helper (`match_void`).
    let shorter = may_specialize(t);
    for w in if shorter { 1 } else { kc }..=max_w {
        // whole-body gate: the decl + region must not be the function's entire body.
        if is_func_body_top && i == 0 && body_start + w == stmts.len() {
            continue;
        }
        let region = &stmts[body_start..body_start + w];
        // Cheapest-reject-first: the non-allocating top-level canon-length check
        // rejects most widths, so run it BEFORE the recursive `block_has_return`
        // return-safety scan. Both are pure `continue` gates, so the order is
        // byte-identical; it just avoids scanning returns for wrong-length regions.
        let top_len = canon_top_len(region, true);
        if top_len != kc {
            if shorter && top_len < kc && top_len >= t.specialized_floor && !block_has_return(region) {
                let cwin = canon_window(canon_cache, t, stmts, body_start, w);
                if charge_unify(t, &cwin)
                    && let Some(u) = try_unify_specialized_site(t, &cwin, current_func)
                    && u.result.as_ref() == Some(&r)
                    && !u.callee_locals.contains(&r)
                    && !block_reads_local(region, &r)
                    && !tail_has_live(last_occ, stmts, i, body_start + w, &u.callee_locals)
                {
                    record_site(&mut site, &mut ambiguous, w, &u, None);
                }
            }
            continue;
        }
        // the region assigns RESULT; it must not itself contain returns.
        if block_has_return(region) {
            continue;
        }
        // An empty window stands for a plain form whose kinds cannot match.
        let cwin = if plain_kinds_may_match(t, region) {
            canon_window(canon_cache, t, stmts, body_start, w)
        } else {
            Window::default()
        };
        // Plain form first; then the result-alias form (`alias_result_leaves`):
        // a leaf that writes RESULT early and keeps using it (`RESULT = E;
        // S(RESULT)…`) is rewritten to `local T = E; S(T)…; RESULT = T` — the
        // shape the callee's `local L = E; S(L)…; return L` unifies against.
        let attempts: [(Window, Option<Vec<Statement>>); 2] = [
            (cwin, None),
            match alias_result_leaves(region, &r, t.captures.uncaptured(&r)) {
                Some(rw) if !block_has_return(&rw) && canon_top_len(&rw, true) == kc && charge_window(t, &rw) => (
                    Window::owned(canon_recurse(canon_top(&rw, true), true)),
                    Some(rw),
                ),
                _ => (Window::default(), None),
            },
        ];
        // A helper returning from its loop: the copy stores and breaks.
        let seed = Bindings { elide_nil: true, ..Bindings::default() };
        if let Some(u) = unify_loop_exits(t, region, &r, seed, current_func)
            && !u.callee_locals.contains(&r)
            && !block_reads_local(region, &r)
            && !tail_has_live(last_occ, stmts, i, body_start + w, &u.callee_locals)
        {
            record_site(&mut site, &mut ambiguous, w, &u, None);
        }
        for (idx, (cw, rewritten)) in attempts.iter().enumerate() {
            if (idx == 0 && cw.is_empty()) || (idx == 1 && rewritten.is_none()) {
                continue;
            }
            let region_eff: &[Statement] = rewritten.as_deref().unwrap_or(region);
            if let Some(u) = try_unify_declared_result(t, cw, current_func) {
                // RESULT must be exactly the declared local and only written (never
                // read) inside the region, so the region is its full computation.
                // A later reassignment of RESULT is FINE: the replacement re-declares
                // it as `local RESULT = f(args)`, so subsequent writes stay valid —
                // we must NOT reject on that. Every OTHER callee-temp, though, must be
                // dead after the region (its declaration is being removed).
                if u.result.as_ref() == Some(&r)
                    // The RESULT register must not ALSO be a region-internal callee temp
                    // (a re-declaration / for-counter shadowing it). On genuine -O2 the
                    // result register and the callee's internal temps are distinct, so
                    // this changes no real match; it mirrors `match_value_prefixed`'s
                    // identical conjunct (the getOwnerId reassignment-collision class)
                    // and keeps the two value matchers symmetric (F10b hardening).
                    && !u.callee_locals.contains(&r)
                    && !block_reads_local(region_eff, &r)
                    && !tail_has_live(last_occ, stmts, i, body_start + w, &u.callee_locals)
                {
                    record_site(&mut site, &mut ambiguous, w, &u, None);
                }
            }
        }
    }
    if ambiguous {
        return None;
    }
    let Some(site) = site else {
        return match_short_circuit(stmts, i, &r, t, is_func_body_top, last_occ, current_func);
    };
    Some(Hit::call(t, 1 + site.width, site.unified, vec![r]))
}

/// `local R = P or f(args)` for a helper whose first guard returns `true`
/// (`f == nil or isCallable(f)`). Luau compiles the comparison `P` as a
/// jump to the store of `true` the copy's first guard takes too, so the
/// site reads `local R; if P or A then R = true else REST end`. With `P`
/// provably boolean (a comparison, `not`, a boolean literal, or `and` /
/// `or` of those), `R` gets `P` exactly where it is `true`, and what is left
/// once `P` is split off is the copy: `if A then R = true else REST end`.
/// `P` runs first and the copy only where it is false, as in `P or
/// f(args)`; the arguments stay inside the copy, nothing is absorbed.
fn match_short_circuit(
    stmts: &[Statement],
    i: usize,
    r: &RcLocal,
    t: &Target,
    is_func_body_top: bool,
    last_occ: &mut Liveness,
    current_func: Option<FnPtr>,
) -> Option<Hit> {
    let at = nth_effective_index(stmts, i + 1, 0)?;
    let Statement::If(branch) = &stmts[at] else { return None };
    let RValue::Binary(or) = &branch.condition else { return None };
    if or.operation != BinaryOperation::Or || !crate::binary::is_boolean(&or.left) || reads_local(&or.left, r) {
        return None;
    }
    let stores_true = {
        let then = branch.then_block.lock();
        let mut real = then.0.iter().filter(|s| !is_match_trivia(s));
        matches!((real.next(), real.next()), (Some(Statement::Assign(store)), None)
            if is_plain_local_write(store, r) && !store.compound
                && matches!(store.right[0], RValue::Literal(Literal::Boolean(true))))
    };
    if !stores_true || (is_func_body_top && i == 0 && at + 1 == stmts.len()) {
        return None;
    }
    let region = vec![Statement::If(If::new(
        or.right.as_ref().clone(),
        Block(branch.then_block.lock().0.clone()),
        Block(branch.else_block.lock().0.clone()),
    ))];
    if canon_top_len(&region, true) != t.pat.len() || block_has_return(&region) || !charge_window(t, &region) {
        return None;
    }
    let u = try_unify_site_any(t, &canon_recurse(canon_top(&region, true), true), current_func)?;
    let complete = u.result.as_ref() == Some(r)
        && !u.callee_locals.contains(r)
        && !block_reads_local(&stmts[at..=at], r)
        && !tail_has_live(last_occ, stmts, i, at + 1, &u.callee_locals);
    if !complete {
        return None;
    }
    let value = Binary::new(or.left.as_ref().clone(), hosted_call(t, u.args.clone(), false), BinaryOperation::Or);
    let mut declaration = Assign::new(vec![LValue::Local(r.clone())], vec![value.into()]);
    declaration.prefix = true;
    let partial = Some(region.iter().map(dbg_stmt_node_count).sum::<usize>().saturating_sub(u.args.iter().map(value_nodes).sum()));
    Some(Hit { host: Some(declaration.into()), partial, mode: "site_short_circuit", ..Hit::call(t, at + 1 - i, u, Vec::new()) })
}

/// Return mode: the copy of a single-valued helper returns its value from
/// the caller (`return isCallable(object.andThen)`), the store of each leaf
/// cloned into the caller's `return`. The window is the rest of the block,
/// returning one value on every path; each `return X` of the pattern
/// unifies with one of the site. Rebuilt as `return f(args)`: the helper
/// gives exactly one value on every path (Luau's `returnsOne`, the only
/// helpers Luau inlines there), as each `return X` of the copy did.
fn match_returned_value(
    stmts: &[Statement],
    i: usize,
    t: &Target,
    is_func_body_top: bool,
    last_occ: &mut Liveness,
    canon_cache: &mut CanonCache,
    current_func: Option<FnPtr>,
) -> Option<Hit> {
    if !t.single_valued || t.loop_exit_at.is_some() || !t.returns.is_empty() || t.falls_off {
        return None;
    }
    let end = stmts.len();
    let kc = t.pat.len();
    if !canon_cache.returns(stmts) || !return_window_may_fit(&stmts[i..end], kc) {
        return None;
    }
    // A whole function body is never one call (the thin-wrapper case):
    // only where its `return` gives more values than the copy's.
    let whole_body = is_func_body_top && i == 0;
    let mut attempt = |window: &[Statement], before: &[RValue], canon_cache: &mut CanonCache| -> Option<Hit> {
        if whole_body && before.is_empty() {
            return None;
        }
        if !block_always_returns(window) || leading_statement_refused(t, window) || leading_condition_refused(t, window) {
            return None;
        }
        if before.is_empty() {
            if canon_cache.returned_shape(window) != Some(kc)
                || t.search.exhausted()
                || !t.search.spend(canon_cache.returned_nodes(window))
            {
                return None;
            }
        } else {
            if block_has_void_return(window) || has_depth_zero_loop_control(window, 0)
                || canon_top_len(window, true) != kc || !charge_window(t, window)
            {
                return None;
            }
        }
        // Keep the original per-attempt charge above. Return-mode caching
        // must neither consume nor grant the ordinary window cache's fuel.
        let canonical = if before.is_empty() {
            canon_cache.returned(stmts, i)
        } else {
            Window::owned(canon_recurse(canon_top(window, true), true))
        };
        if !charge_unify(t, &canonical) {
            return None;
        }
        let u = match try_unify_seeded(t, &canonical, current_func, Bindings { returning: true, ..Bindings::default() }) {
            Some(u) => u,
            // A copy whose constant arguments Luau folded, its value
            // returned by the caller (`return compareNumbers(a, b, true)`
            // as the whole body of a sorter): the specializations unify
            // with its returns as stores into one result.
            None if before.is_empty() && may_specialize(t) => {
                let result = RcLocal::default();
                let stores = returns_as_stores(&canonical, &result)?;
                let mut u = try_unify_specialized_site(t, &stores, current_func)?;
                if u.result.as_ref() != Some(&result) {
                    return None;
                }
                u.result = None;
                u
            }
            None => return None,
        };
        if u.result.is_some() || tail_has_live(last_occ, stmts, i, end, &u.callee_locals) {
            return None;
        }
        // Those values ran before the copy and now run before the call:
        // each a constant, or a local neither the copy nor a closure writes.
        if !before.is_empty() {
            let mut written = FxHashSet::default();
            collect_written(window, &mut written);
            let stable = |value: &RValue| match value {
                RValue::Literal(_) => true,
                RValue::Local(local) => {
                    !written.contains(local) && !u.callee_locals.contains(local) && !t.captures.closure_written(local)
                }
                _ => false,
            };
            if !before.iter().all(stable) {
                return refused("returned_before_unstable");
            }
        }
        let mode = if before.is_empty() { "site_returned" } else { "site_returned_tuple" };
        Some(Hit { returns_value: true, returned_before: before.to_vec(), mode, ..Hit::call(t, end - i, u, Vec::new()) })
    };
    if let Some(hit) = attempt(&stmts[i..end], &[], canon_cache) {
        return Some(hit);
    }
    // The caller's `return` may give values before the copy's: the same
    // ones on every path (`return p, f(x)`, the copy's leaves each `return
    // p, A`), split off.
    let prefix = canon_cache.returned_prefix(stmts, i)?;
    let (stripped, before) = prefix.as_ref();
    attempt(stripped, before, canon_cache)
}

/// `stmts`, a window returning on every path, with each `return v1, ...,
/// vn, x` cut to `return x`, and `v1, ..., vn`: one to several values, the
/// same ones (constants and locals) in every `return`. `None` where the
/// returns give one value, differ before the last one, or a `return` sits
/// in a loop.
fn returned_before(stmts: &[Statement]) -> Option<(Vec<Statement>, Vec<RValue>)> {
    fn cut(stmts: &[Statement], before: &mut Option<Vec<RValue>>) -> Option<Vec<Statement>> {
        let mut out = Vec::with_capacity(stmts.len());
        for statement in stmts {
            match statement {
                Statement::Return(ret) => {
                    let (last, values) = ret.values.split_last()?;
                    if values.is_empty() || !values.iter().all(|v| matches!(v, RValue::Local(_) | RValue::Literal(_))) {
                        return None;
                    }
                    match before {
                        Some(seen) if seen.len() != values.len() || !seen.iter().zip(values).all(|(a, b)| rvalue_exact_eq(a, b)) => return None,
                        Some(_) => {}
                        None => *before = Some(values.to_vec()),
                    }
                    out.push(Statement::Return(Return::new(vec![last.clone()])));
                }
                Statement::If(branch) => out.push(
                    If::new(
                        branch.condition.clone(),
                        Block(cut(&branch.then_block.lock().0, before)?),
                        Block(cut(&branch.else_block.lock().0, before)?),
                    )
                    .into(),
                ),
                other if statement_has_return(other) => return None,
                other => out.push(other.clone()),
            }
        }
        Some(out)
    }
    // Cheapest reject first: the first `return` gives one value.
    fn first_arity(stmts: &[Statement]) -> Option<usize> {
        stmts.iter().find_map(|statement| match statement {
            Statement::Return(ret) => Some(ret.values.len()),
            Statement::If(branch) => first_arity(&branch.then_block.lock().0).or_else(|| first_arity(&branch.else_block.lock().0)),
            _ => None,
        })
    }
    if first_arity(stmts)? < 2 {
        return None;
    }
    let mut before = None;
    let stripped = cut(stmts, &mut before)?;
    Some((stripped, before?))
}

/// Whether no window opening with `stmts` can match a value pattern opening
/// with an `if`, read off the first statement's condition alone: canon keeps
/// an `if` heading a window, its condition negated where a guard folds what
/// follows, and the unification compares the conditions first, from no
/// bindings, directly or negated ([`unify_stmt`]'s flip).
fn leading_condition_refused(t: &Target, stmts: &[Statement]) -> bool {
    let (Some(Statement::If(pattern)), Some(Statement::If(head))) = (t.pat.first(), stmts.iter().find(|s| !is_match_trivia(s))) else {
        return false;
    };
    let refused = |condition: &RValue| unify_rvalue(&t.ctx(), &pattern.condition, condition, &mut Bindings::default()).is_err();
    if !refused(&head.condition) {
        return false;
    }
    let negated = negate_canon(head.condition.clone());
    if !refused(&negated) {
        return false;
    }
    refused(&negate_canon(negated))
}

/// Whether the window `stmts`, running to the end of its block, may
/// canonicalize to `kc` statements, read off its first `kc + 2` statements:
/// past those, only a guard among the first `kc` folds it that short
/// ([`canon_top_len`]; E1 takes one statement off the end at most).
fn return_window_may_fit(stmts: &[Statement], kc: usize) -> bool {
    let mut seen = 0;
    for statement in stmts.iter().filter(|s| !is_match_trivia(s)) {
        if seen < kc && is_foldable_guard(statement) {
            return true;
        }
        seen += 1;
        if seen >= kc + 2 {
            return false;
        }
    }
    true
}

/// Whether `stmts` hold a `return` of no value, nested blocks included.
fn block_has_void_return(stmts: &[Statement]) -> bool {
    stmts.iter().any(|s| match s {
        Statement::Return(r) => r.values.is_empty(),
        Statement::If(f) => block_has_void_return(&f.then_block.lock().0) || block_has_void_return(&f.else_block.lock().0),
        Statement::While(w) => block_has_void_return(&w.block.lock().0),
        Statement::Repeat(r) => block_has_void_return(&r.block.lock().0),
        Statement::NumericFor(nf) => block_has_void_return(&nf.block.lock().0),
        Statement::GenericFor(gf) => block_has_void_return(&gf.block.lock().0),
        _ => false,
    })
}

/// A value helper's result stored into a local the caller already has
/// (`buf = expand(buf, offset + 1, state)`): no declaration marks the
/// window, which ends every path with a leaf's store `R = X` (its terminal
/// writes). On a path returning the very argument the caller passes as `R`,
/// Luau's copy stores nothing (a register into itself); such a leaf matches
/// an empty block once that identity parameter is pre-bound to `R`
/// ([`Bindings::elide`]), tried for each one after the plain form. Rebuilt
/// as `R = f(args)`; [`absorb_arguments`] declares `R` instead where it is
/// the argument's own temp (`local t = f(E)`).
fn match_assigned_value(
    stmts: &[Statement],
    i: usize,
    t: &Target,
    is_func_body_top: bool,
    last_occ: &mut Liveness,
    canon_cache: &mut CanonCache,
    current_func: Option<FnPtr>,
) -> Option<Hit> {
    if t.loop_exit_at.is_some() || !t.returns.is_empty() {
        return None;
    }
    // Every window as long as the pattern opens with the statement at `i`;
    // the bindings fixed in advance only narrow what unifies with it. A copy
    // Luau specialized may be shorter (`match_value`), its first statements
    // folded away.
    let whole = !leading_statement_refused(t, &stmts[i..]);
    let shorter = may_specialize(t);
    if !whole && !shorter {
        return None;
    }
    let returned = if shorter { returned_kinds(&t.pat) } else { 0 };
    let kc = t.pat.len();
    let max_w = raw_width_for_effective(stmts, i, t.pat_raw_len + 1);
    let mut site: Option<Site> = None;
    let mut ambiguous = false;
    let mut declared = false;
    let narrowest = if shorter { 1 } else { kc };
    let mut grown = WindowGrowth::new(stmts, i, narrowest);
    for w in narrowest..=max_w {
        let (top_len, has_return) = grown.extend_to(stmts, i + w);
        if is_func_body_top && i == 0 && i + w == stmts.len() {
            continue;
        }
        let region = &stmts[i..i + w];
        if top_len != kc || has_return {
            if shorter && top_len < kc && top_len >= t.specialized_floor && !has_return
                && let Some(result) = terminal_store(region)
                && stored_kind_may_match(region, returned)
            {
                let cwin = canon_window(canon_cache, t, stmts, i, w);
                let seed = Bindings { result: Some(result.clone()), assigned: true, ..Bindings::default() };
                if charge_unify(t, &cwin)
                    && let Some(u) = try_seeded_specialization(t, &cwin, current_func, &seed)
                    && u.result.as_ref() == Some(&result)
                    && !u.callee_locals.contains(&result)
                    && !tail_has_live(last_occ, stmts, i, i + w, &u.callee_locals)
                    && !(t.lines.as_ref().is_some_and(|lines| lines.absent(current_func, t.proto)))
                {
                    record_site(&mut site, &mut ambiguous, w, &u, None);
                }
            }
            continue;
        }
        if !whole {
            continue;
        }
        let Some(result) = terminal_store(region) else { continue };
        let seed = Bindings { assigned: true, ..Bindings::default() };
        if let Some(u) = unify_loop_exits(t, region, &result, seed, current_func)
            && !u.callee_locals.contains(&result)
            && !tail_has_live(last_occ, stmts, i, i + w, &u.callee_locals)
        {
            record_site(&mut site, &mut ambiguous, w, &u, None);
            continue;
        }
        if !plain_kinds_may_match(t, region) {
            continue;
        }
        let cwin = canon_window(canon_cache, t, stmts, i, w);
        for elided in std::iter::once(None).chain(t.identity_params.iter().map(Some)) {
            if cwin.is_empty() || !charge_unify(t, &cwin) {
                break;
            }
            let mut seed = Bindings { result: Some(result.clone()), assigned: true, ..Bindings::default() };
            if let Some(param) = elided {
                seed.params.insert(param.clone(), RValue::Local(result.clone()));
                seed.elide = Some(param.clone());
            }
            if let Some(u) = try_unify_seeded(t, &cwin, current_func, seed)
                && !u.callee_locals.contains(&result)
                && !tail_has_live(last_occ, stmts, i, i + w, &u.callee_locals)
            {
                record_site(&mut site, &mut ambiguous, w, &u, None);
            }
        }
        // The helper's own local the copy keeps the result in, declared at
        // its top (`local ok, result = invoke(); if not ok then result =
        // nil ... end`): the call declares it.
        // A closure holding its cell would see the stores into it, where the
        // helper's closure holds its own local.
        if site.is_none()
            && elided_declaration(region, &result)
            && !closures_capture_any(region, std::slice::from_ref(&result))
            && !t.captures.closure_written(&result)
            && !cwin.is_empty()
            && charge_unify(t, &cwin)
            && let Some(mut u) = try_unify_seeded(t, &cwin, current_func, Bindings { result: Some(result.clone()), ..Bindings::default() })
            && u.result.as_ref() == Some(&result)
        {
            u.callee_locals.remove(&result);
            if !tail_has_live(last_occ, stmts, i, i + w, &u.callee_locals) {
                record_site(&mut site, &mut ambiguous, w, &u, None);
                declared = true;
            }
        }
    }
    if ambiguous {
        return None;
    }
    let site = site?;
    let result = site.unified.result.clone()?;
    Some(Hit { assign: !declared, ..Hit::call(t, site.width, site.unified, vec![result]) })
}

/// Whether a top-level statement of `region` declares `local` (with others,
/// `local ok, result = ...`).
fn elided_declaration(region: &[Statement], local: &RcLocal) -> bool {
    region.iter().any(|statement| {
        matches!(statement, Statement::Assign(declaration)
            if declaration.prefix && declaration.left.iter().any(|left| matches!(left, LValue::Local(declared) if declared == local)))
    })
}

/// The local the leaf stores of a region write: its last statement `R = X`,
/// or the first such store at the end of an arm of the `if` ending it.
/// [`kind_bit`]s of the values `stmts` returns, or of what a constant may
/// fold one to (an arm of a select); every kind where one is a local.
fn returned_kinds(stmts: &[Statement]) -> u32 {
    fn value(returned: &RValue) -> u32 {
        match returned {
            RValue::Local(_) => u32::MAX,
            RValue::Binary(binary) if matches!(binary.operation, BinaryOperation::And | BinaryOperation::Or) => {
                kind_bit(returned) | value(&binary.left) | value(&binary.right)
            }
            RValue::IfExpression(select) => kind_bit(returned) | value(&select.then_value) | value(&select.else_value),
            _ => kind_bit(returned),
        }
    }
    stmts.iter().fold(0, |kinds, statement| kinds | match statement {
        Statement::Return(ret) => ret.values.iter().fold(0, |kinds, returned| kinds | value(returned)),
        other => nested_blocks(other).iter().fold(0, |kinds, block| kinds | returned_kinds(&block.lock().0)),
    })
}

/// Whether the store a window ends with may be a value of these
/// [`returned_kinds`]: a cheap gate before a specialized copy is built.
fn stored_kind_may_match(stmts: &[Statement], returned: u32) -> bool {
    match stmts.iter().rev().find(|statement| !is_match_trivia(statement)) {
        Some(Statement::Assign(assign)) => assign.right.first().is_some_and(|stored| kind_bit(stored) & returned != 0),
        _ => true,
    }
}

fn terminal_store(stmts: &[Statement]) -> Option<RcLocal> {
    match stmts.iter().rev().find(|statement| !is_match_trivia(statement))? {
        Statement::Assign(assign)
            if !assign.prefix && !assign.parallel && !assign.compound && assign.left.len() == 1 && assign.right.len() == 1 =>
        {
            assign.left[0].as_local().cloned()
        }
        Statement::If(branch) => {
            terminal_store(&branch.then_block.lock().0).or_else(|| terminal_store(&branch.else_block.lock().0))
        }
        _ => None,
    }
}

/// The cheap first-statement gate of [`match_assigned_value`], whose window
/// has no declaration to look for: it opens with a statement of `pat[0]`'s
/// kind, or an `if` canon may fuse into an assignment or a return (N4, N5),
/// or, for a pattern opening with its value `return X`, the store `R = X`;
/// with the same fixed name where both have one (`head_key`, the head's
/// `stmt_anchor_key`).
fn assign_head_may_match(t: &Target, head: Option<&Statement>, head_key: Option<u64>) -> bool {
    let Some(head) = head else { return false };
    let kinds = match (&t.pat[0], head) {
        (Statement::Return(_), Statement::Assign(_) | Statement::If(_)) | (Statement::Assign(_), Statement::If(_)) => true,
        (pattern, site) => std::mem::discriminant(pattern) == std::mem::discriminant(site),
    };
    kinds && !matches!((head_key, t.pat0_anchor_key), (Some(site), Some(pattern)) if site != pattern)
}

/// The arguments Luau evaluated into registers before the inlined body, as
/// declarations right before the window `stmts[i..i + hit.consume]`: a temp
/// for an argument the body reads more than once (`local t = E`, bound as
/// that argument), or the fresh local of a parameter the body writes
/// (`local L = E`, bound as that parameter). They are taken into the call,
/// `E` moving into its argument, while they come in parameter order, before
/// any argument the body evaluates where it reads it (`Unified::first_moved`),
/// and are read nowhere else. A written parameter left without one stands
/// for the caller local SSA coalesced it into: dead after the window (the
/// callee-local check) and captured by no closure, as private as the
/// parameter was. A taken temp that is the result local, alive after the
/// window, becomes the call's declaration (`local t = f(E)`): an assigned
/// result, or the argument a discard target's call hands back. `None`
/// refuses the site.
fn absorb_arguments(
    stmts: &[Statement],
    i: usize,
    t: &Target,
    mut hit: Hit,
    last_occ: &mut Liveness,
    is_func_body_top: bool,
) -> Option<Hit> {
    let end = i + hit.consume;
    let result: Option<RcLocal> = if hit.assign && hit.results.len() == 1 {
        hit.results.first().cloned()
    } else if hit.results.is_empty() && hit.host.is_none() {
        t.returns_parameter
            .as_ref()
            .and_then(|param| t.param_order.iter().position(|p| p == param))
            .and_then(|at| hit.args.get(at))
            .and_then(RValue::as_local)
            .cloned()
    } else {
        None
    };
    let reads = |value: &RValue, local: &RcLocal| value.any_local_read(&mut |read| read == local);
    let mut taken: Vec<(usize, RcLocal, RValue)> = Vec::new();
    let mut declared = None;
    let mut start = i;
    // A host statement holds the call itself; its arguments stay as found,
    // unless it holds the call first of all it evaluates
    // (`Hit::placeholder`).
    let into_host = hit.placeholder.is_some();
    // Past values that nothing an argument's expression runs can change
    // (`math.max(v, 0, hashInt(record.Id, 7))`, where Luau evaluated
    // `record.Id` after `v` and `0` too), the temps go in as well.
    let mut below = if hit.host.is_some() && !into_host && !hit.host_inert { 0 } else { hit.first_moved.unwrap_or(usize::MAX) };
    // Reads of the host's own, the arguments of the call it holds aside.
    let host_reads = |local: &RcLocal| {
        hit.host.as_ref().is_some_and(|host| {
            let in_call = if into_host {
                0
            } else {
                hit.args.iter().map(|arg| usize::from(matches!(arg, RValue::Local(read) if read == local)) + arg_nested_reads(arg, local)).sum()
            };
            count_local_reads(std::slice::from_ref(host), local) > in_call
        })
    };
    // The varargs spread into the last parameters (`local _, value = ...`
    // for `f("Stats", key, ...)`), from where the call passes `...`.
    let mut spread: Option<(usize, RValue)> = None;
    while let Some(k) = (0..start).rev().find(|&k| !is_match_trivia(&stmts[k])) {
        let Statement::Assign(declaration) = &stmts[k] else { break };
        if spread.is_none()
            && taken.is_empty()
            && let Some(at) = vararg_spread(declaration, &hit.args, &mut |local| {
                tail_has_live(last_occ, stmts, i, end, &FxHashSet::from_iter([local.clone()])) || host_reads(local)
            })
            && at < below
            && !hit.written.iter().any(|&written| written >= at)
            // `...` fills every parameter after it too: the declared ones
            // only, or ones the body never reads (`show(..., nil)` stays).
            && t.param_order.iter().skip(at + declaration.left.len()).all(|param| t.unread.contains(param))
            && !(is_func_body_top && k == 0 && end == stmts.len())
        {
            spread = Some((at, crate::untruncated(declaration.right[0].clone())));
            below = at;
            start = k;
            continue;
        }
        let ([LValue::Local(local)], [init]) = (declaration.left.as_slice(), declaration.right.as_slice()) else { break };
        if !declaration.prefix || declaration.parallel || declaration.compound || matches!(init, RValue::Closure(_)) {
            break;
        }
        let Some(at) = hit.args.iter().position(|arg| matches!(arg, RValue::Local(read) if read == local)) else { break };
        // A guarded value (`character and character:FindFirstChildOfClass(...)`)
        // keeps its name: the bytecode is the same either way, and it reads as
        // the local the source almost always gave it, not as an argument.
        if declared_by_source(local, init, t.param_order.get(at))
            || matches!(init, RValue::Binary(binary) if binary.operation == BinaryOperation::And)
        {
            break;
        }
        let read_elsewhere = hit.args.iter().enumerate().any(|(other, arg)| other != at && reads(arg, local))
            || taken.iter().any(|(_, _, later)| reads(later, local))
            || host_reads(local);
        // Never the whole body of a function in one call.
        if at >= below || read_elsewhere || (is_func_body_top && k == 0 && end == stmts.len()) {
            break;
        }
        let alive = tail_has_live(last_occ, stmts, i, end, &FxHashSet::from_iter([local.clone()]));
        if alive {
            if result.as_ref() != Some(local) {
                break;
            }
            declared = Some(local.clone());
        }
        taken.push((at, local.clone(), init.clone()));
        below = at;
        start = k;
    }
    // A store's base Luau evaluated before the stored value, into a temp
    // right before the arguments' (`local m = A; local t = E; m.k = f(t)`
    // is `A.k = f(E)`): read nowhere but there, with a constant key. Luau
    // evaluates a base that is not one of the function's locals before the
    // value, where the temp stood.
    if into_host
        && let Some(k) = (0..start).rev().find(|&k| !is_match_trivia(&stmts[k]))
        && let Statement::Assign(declaration) = &stmts[k]
        && let ([LValue::Local(base)], [address]) = (declaration.left.as_slice(), declaration.right.as_slice())
        && declaration.prefix
        && !declaration.parallel
        && !declaration.compound
        && !matches!(address, RValue::Local(_) | RValue::Closure(_))
        && !declared_by_source(base, address, None)
        && !(is_func_body_top && k == 0 && end == stmts.len())
        && let Some(Statement::Assign(store)) = &hit.host
        && let [LValue::Index(index)] = store.left.as_slice()
        && matches!((index.left.as_ref(), index.right.as_ref()), (RValue::Local(read), RValue::Literal(_)) if read == base)
        && count_local_reads(std::slice::from_ref(hit.host.as_ref().unwrap()), base) == 1
        && !hit.args.iter().any(|arg| reads(arg, base))
        && !taken.iter().any(|(_, _, init)| reads(init, base))
        && !tail_has_live(last_occ, stmts, i, end, &FxHashSet::from_iter([base.clone()]))
    {
        let address = crate::untruncated(address.clone());
        if let Some(Statement::Assign(store)) = &mut hit.host
            && let [LValue::Index(index)] = store.left.as_mut_slice()
        {
            *index.left = address;
        }
        start = k;
    }
    // An assigned result whose temp went with the rest and is read nowhere
    // after: the call is for its effects only.
    let result_taken = result.as_ref().is_some_and(|result| taken.iter().any(|(_, local, _)| local == result));
    let taken_at: Vec<usize> = taken.iter().map(|(at, ..)| *at).collect();
    let found_args = hit.args.clone();
    for (at, _, init) in taken {
        hit.args[at] = crate::untruncated(init);
    }
    if let Some((at, varargs)) = spread {
        hit.args.truncate(at);
        hit.args.push(varargs);
        // `...` gives the parameters after it what they had: no `nil` fills them.
        hit.read_arity = hit.args.len();
    }
    // The host holds the call already: its arguments too.
    if !taken_at.is_empty()
        && !into_host
        && let Some(host) = &mut hit.host
    {
        let (f_local, args) = (hit.f_local.clone(), hit.args.clone());
        let mut replaced = false;
        host.traverse_rvalues(&mut |value| {
            if let RValue::Call(call) | RValue::Select(Select::Call(call)) = value
                && !replaced
                && matches!(call.value.as_ref(), RValue::Local(callee) if *callee == f_local)
                && args_vec_eq(&call.arguments, &found_args)
            {
                call.arguments = args.clone();
                replaced = true;
            }
        });
        if !replaced {
            return refused("hosted_call_not_found");
        }
    }
    for &at in hit.written.iter().filter(|at| !taken_at.contains(at)) {
        let Some(RValue::Local(local)) = hit.args.get(at) else { return refused("written_parameter_unbound") };
        // The host holds the call, or the placeholder it goes in.
        let private = t.captures.uncaptured(local)
            || hit.host.as_ref().is_some_and(|host| private_to_copy(stmts, i, end, host, usize::from(hit.placeholder.is_none()), local));
        // A handed back local the call did not declare keeps its old value.
        let handed_back = result.as_ref() == Some(local) && tail_has_live(last_occ, stmts, i, end, &FxHashSet::from_iter([local.clone()]));
        if !private || handed_back || hit.args.iter().enumerate().any(|(other, arg)| other != at && reads(arg, local)) {
            return refused("written_parameter_unbound");
        }
    }
    match declared {
        Some(local) => {
            hit.results = vec![local];
            hit.assign = false;
        }
        None if hit.assign && result_taken => {
            hit.results.clear();
            hit.assign = false;
        }
        None => {}
    }
    hit.absorbed = i - start;
    Some(hit)
}

/// Where `local a, b = ...` gives the last arguments of `args`: each of
/// `a, b` the argument at its place (one past the end, or `nil` standing for
/// a parameter nothing reads, only where nothing reads it), and none read by
/// another argument or after the window (`live`).
fn vararg_spread(declaration: &Assign, args: &[RValue], live: &mut dyn FnMut(&RcLocal) -> bool) -> Option<usize> {
    if !declaration.prefix || declaration.parallel || declaration.compound
        || !matches!(declaration.right.as_slice(), [RValue::VarArg(_) | RValue::Select(Select::VarArg(_))])
    {
        return None;
    }
    let locals: Vec<&RcLocal> = declaration.left.iter().map(LValue::as_local).collect::<Option<_>>()?;
    let (j, at) = locals.iter().enumerate().find_map(|(j, local)| {
        args.iter().position(|arg| matches!(arg, RValue::Local(read) if read == *local)).map(|at| (j, at))
    })?;
    let at = at.checked_sub(j)?;
    if at + locals.len() < args.len() {
        return None;
    }
    let read_by_others = |local: &RcLocal, own: usize| {
        args.iter().enumerate().any(|(other, arg)| other != own && arg.any_local_read(&mut |read| read == local))
    };
    locals.iter().enumerate().all(|(j, local)| {
        let own = at + j;
        let in_place = match args.get(own) {
            Some(RValue::Local(read)) => read == *local,
            Some(RValue::Literal(Literal::Nil)) | None => !args.iter().any(|arg| arg.any_local_read(&mut |read| read == *local)),
            Some(_) => false,
        };
        in_place && !read_by_others(local, own) && !live(local)
    })
    .then_some(at)
}

/// Whether `local`, the parameter local a copy evaluated in place in `host`
/// had its function literal write, was that copy's alone: declared in this
/// block before it, used nowhere else, and read `calls` times in `host`
/// (by the call there, if built). The helper's own parameter then stands for it: the call passes
/// the value the literal would have captured, and nothing else saw the
/// writes (`local name = nil; t.Cutscene = function() name = name or "x"
/// end` is `t.Cutscene = f(name)`).
fn private_to_copy(stmts: &[Statement], i: usize, end: usize, host: &Statement, calls: usize, local: &RcLocal) -> bool {
    let declared = stmts[..i].iter().any(|statement| {
        matches!(statement, Statement::Assign(declaration)
            if declaration.prefix && declaration.left.iter().any(|left| matches!(left, LValue::Local(l) if l == local)))
    });
    let mut written = FxHashSet::default();
    collect_written(&stmts[end..], &mut written);
    collect_written(std::slice::from_ref(host), &mut written);
    declared
        && !written.contains(local)
        && count_local_reads(std::slice::from_ref(host), local) == calls
        && count_local_reads(&stmts[..i], local) + count_local_reads(&stmts[end..], local) == 0
}

/// A declaration `local L = init` the source wrote, which stays declared
/// (D4): a service or module handle, which the SSA inliner keeps declared
/// as well, or a local with a debug name other than the helper parameter it
/// is the argument of (Luau names the register of an argument it evaluates
/// for an inlined call after the parameter), or an inferred conditional
/// result.
fn declared_by_source(local: &RcLocal, init: &RValue, param: Option<&RcLocal>) -> bool {
    if crate::inline_temps::is_service_or_require_handle(init) {
        return true;
    }
    if !local.preserve_binding() {
        return false;
    }
    let parameter = param.and_then(|param| param.0.lock().source_name().map(str::to_owned));
    let local = local.0.lock();
    local.4.conditional_result || local.2.iter().any(|binding| parameter.as_deref() != Some(binding.name.as_str()))
}

/// A value helper returning from inside a loop (`Target::loop_exit_at`),
/// inlined as `local r = f(args)`: `PRE; local r; local ok = true; for … do
/// if c then r = x; ok = false; break end end; if ok then REST end`, the two
/// declarations in either order ([`unflag_value_loop`]). The window ends with
/// the loop, or with the flag's `if` right after it.
fn match_value_loop(
    stmts: &[Statement],
    i: usize,
    t: &Target,
    is_func_body_top: bool,
    last_occ: &mut Liveness,
    current_func: Option<FnPtr>,
) -> Option<Hit> {
    let pre_len = t.loop_exit_at?;
    // Cheapest rejects first: the loop of the pattern's kind at its place,
    // after the helper's leading statements and the two declarations.
    let looped = nth_effective_index(stmts, i, pre_len + 2)?;
    if std::mem::discriminant(&stmts[looped]) != std::mem::discriminant(&t.pat[pre_len]) {
        return None;
    }
    let first = nth_effective_index(stmts, i, pre_len)?;
    let second = nth_effective_index(stmts, first + 1, 0)?;
    let (result, flag) = match (result_decl(&stmts[first]), flag_decl(&stmts[second])) {
        (Some(result), Some(flag)) => (result, flag),
        _ => (result_decl(&stmts[second])?, flag_decl(&stmts[first])?),
    };
    let guard = nth_effective_index(stmts, looped + 1, 0).filter(|&g| {
        matches!(&stmts[g], Statement::If(branch) if matches!(&branch.condition, RValue::Local(read) if *read == flag))
    });
    let end = guard.map_or(looped, |g| g) + 1;
    if is_func_body_top && i == 0 && end == stmts.len() {
        return None;
    }
    // The only `return`s of the window are the ones given back.
    if block_has_return(&stmts[i..end]) {
        return None;
    }
    let window = unflag_value_loop(&stmts[i..first], &stmts[looped], guard.map(|g| &stmts[g]), &result, &flag)?;
    if canon_top_len(&window, true) != t.pat.len() || !charge_window(t, &window) {
        return None;
    }
    let u = try_unify_site_any(t, &canon_recurse(canon_top(&window, true), true), current_func)?;
    let mut dead = |set: &FxHashSet<RcLocal>| !tail_has_live(last_occ, stmts, i, end, set);
    let complete = u.result.as_ref() == Some(&result)
        && !u.callee_locals.contains(&result)
        && !u.callee_locals.contains(&flag)
        && !block_reads_local(&window, &result)
        && dead(&u.callee_locals)
        && dead(&FxHashSet::from_iter([flag]));
    complete.then(|| Hit::call(t, end - i, u, vec![result]))
}

/// A value helper returning its own local after a loop it returns from
/// (`local sum = 0; for ... do sum += v; if sum > 100 then return 100 end
/// end; return sum`), the local in the result's register (Luau's move
/// elision): the copy stores each loop return into it and breaks (`sum =
/// 100; break`), and its last `return` has nothing to store. Unified with
/// those exits given back as returns and the last `return` elided;
/// rebuilt as `local sum = f(args)`. No closure of the window may capture
/// the local, which lives on after it.
fn match_own_local_loop(
    stmts: &[Statement],
    i: usize,
    t: &Target,
    is_func_body_top: bool,
    last_occ: &mut Liveness,
    current_func: Option<FnPtr>,
) -> Option<Hit> {
    let [prefix @ .., looped, Statement::Return(ret)] = t.pat.as_slice() else { return None };
    let [RValue::Local(own)] = ret.values.as_slice() else { return None };
    let k = prefix.iter().position(|statement| {
        matches!(statement, Statement::Assign(declaration) if declaration.prefix && matches!(declaration.left.as_slice(), [LValue::Local(local)] if local == own))
    });
    // A parameter the helper writes is the copy's local declared from its
    // argument right before ([`absorb_arguments`] takes that in).
    let declared = match k {
        Some(k) => nth_effective_index(stmts, i, k)?,
        None if t.written_params.contains(own) => (0..i).rev().find(|&at| !is_match_trivia(&stmts[at]))?,
        None => return None,
    };
    let Statement::Assign(declaration) = &stmts[declared] else { return None };
    let (true, [LValue::Local(r)]) = (declaration.prefix, declaration.left.as_slice()) else { return None };
    // Where code follows, the structurer leaves the exits a flag (`local ok
    // = true; ... r = x; ok = false; break ...; if ok then end`).
    let first = nth_effective_index(stmts, i, prefix.len())?;
    let flag = flag_decl(&stmts[first]);
    let at = if flag.is_some() { nth_effective_index(stmts, first + 1, 0)? } else { first };
    if loop_body(looped).is_none() || std::mem::discriminant(&stmts[at]) != std::mem::discriminant(looped) {
        return None;
    }
    let guard = flag.as_ref().and_then(|flag| {
        nth_effective_index(stmts, at + 1, 0).filter(|&g| matches!(&stmts[g], Statement::If(branch)
            if matches!(&branch.condition, RValue::Local(read) if read == flag)
                && branch.then_block.lock().0.iter().all(is_match_trivia)
                && branch.else_block.lock().0.iter().all(is_match_trivia)))
    });
    let end = guard.unwrap_or(at) + 1;
    if (is_func_body_top && i == 0 && end == stmts.len()) || block_has_return(&stmts[i..end]) {
        return None;
    }
    let mut window = stmts[i..first].to_vec();
    window.push(match &flag {
        Some(flag) => return_from_loop(&stmts[at], flag, Some(r))?,
        None => returned_loop_exits(&stmts[at], r)?,
    });
    if !charge_window(t, &window) {
        return None;
    }
    let seed = Bindings { result: Some(r.clone()), elide: Some(own.clone()), loop_exits: true, ..Bindings::default() };
    let mut u = try_unify_seeded(t, &canon_recurse(canon_top(&window, true), true), current_func, seed)?;
    if u.result.as_ref() != Some(r) || !u.callee_locals.remove(r) || closures_capture_any(&stmts[i..end], std::slice::from_ref(r))
        || tail_has_live(last_occ, stmts, i, end, &u.callee_locals)
        || flag.is_some_and(|flag| tail_has_live(last_occ, stmts, i, end, &FxHashSet::from_iter([flag])))
    {
        return None;
    }
    // Declared before the window, the local is the call's declaration
    // only where its argument's copy is taken in.
    Some(Hit { mode: "site_own_local", assign: k.is_none(), ..Hit::call(t, end - i, u, vec![r.clone()]) })
}

/// `looped` with each `r = x; break` of its own (in its body and the
/// arms there, not in a nested loop) as `return x`; `None` where it has
/// none.
fn returned_loop_exits(looped: &Statement, r: &RcLocal) -> Option<Statement> {
    fn exits(stmts: &[Statement], r: &RcLocal, converted: &mut bool) -> Vec<Statement> {
        let mut out = Vec::with_capacity(stmts.len());
        let mut index = 0;
        while index < stmts.len() {
            match (&stmts[index], stmts.get(index + 1)) {
                (Statement::Assign(store), Some(Statement::Break(_))) if is_plain_local_write(store, r) && !store.compound => {
                    out.push(Return::new(store.right.clone()).into());
                    *converted = true;
                    index += 2;
                    continue;
                }
                (Statement::If(branch), _) => out.push(If::new(
                    branch.condition.clone(),
                    Block(exits(&branch.then_block.lock().0, r, converted)),
                    Block(exits(&branch.else_block.lock().0, r, converted)),
                ).into()),
                (statement, _) => out.push(statement.clone()),
            }
            index += 1;
        }
        out
    }
    let mut converted = false;
    let mut looped = looped.clone();
    let body = loop_body(&looped)?;
    let replaced = exits(&body.lock().0, r, &mut converted);
    if !converted {
        return None;
    }
    let block = Arc::new(Mutex::new(Block(replaced)));
    match &mut looped {
        Statement::While(node) => node.block = block,
        Statement::Repeat(node) => node.block = block,
        Statement::NumericFor(node) => node.block = block,
        Statement::GenericFor(node) => node.block = block,
        _ => unreachable!(),
    }
    Some(looped)
}

/// `local flag = true` -> `flag`.
fn flag_decl(statement: &Statement) -> Option<RcLocal> {
    let Statement::Assign(assign) = statement else { return None };
    match (assign.left.as_slice(), assign.right.as_slice()) {
        ([LValue::Local(flag)], [RValue::Literal(Literal::Boolean(true))]) if assign.prefix && !assign.parallel => {
            Some(flag.clone())
        }
        _ => None,
    }
}

/// `local RESULT = E` at `d`: SSA already fused the value branch into the
/// RESULT declaration (`c and K or B`), and canon fuses the helper's return
/// diamonds the same way. `stmts[i..d]` are the callee's leading statements
/// (`AtPrefix`, none for `AtResultDecl`). The window unifies as `<prefix>;
/// local RESULT; RESULT = E`, under the gates of the two value matchers.
fn match_declared_value(
    stmts: &[Statement],
    i: usize,
    d: usize,
    t: &Target,
    is_func_body_top: bool,
    last_occ: &mut Liveness,
    current_func: Option<FnPtr>,
    // `stmts[i..d]`, shared by the plain forms.
    site: &SitePrefix,
) -> Option<Hit> {
    let Statement::Assign(decl) = &stmts[d] else { return None };
    if !decl.prefix || decl.parallel || decl.left.len() != 1 || decl.right.len() != 1 {
        return None;
    }
    let LValue::Local(r) = &decl.left[0] else { return None };
    if is_func_body_top && i == 0 && d + 1 == stmts.len() {
        return None;
    }
    let prefix = &stmts[i..d];
    // The declaration counts as the store it stands for: canon reads no flag
    // of an assignment.
    if canon_top_len_of(stmts[i..=d].iter(), true) != t.pat.len() || block_has_return(prefix) {
        return None;
    }
    // A lone store is its own canon: unify its first statement, the store,
    // before copying it (`head_refused`; an earlier one was the caller's).
    let lone = i == d;
    if lone && !may_specialize(t) && unify_assignment(t, &t.ctx(), &t.pat[0], decl, false, &mut Bindings::default()).is_err() {
        return None;
    }
    let u = site.unify_store(t, Statement::Assign(Assign { prefix: false, ..decl.clone() }), current_func)?;
    let complete = u.result.as_ref() == Some(r)
        && !u.callee_locals.contains(r)
        && !block_reads_local(prefix, r)
        && !tail_has_live(last_occ, stmts, i, d + 1, &u.callee_locals);
    complete.then(|| Hit::call(t, d + 1 - i, u, vec![r.clone()]))
}

/// `<prefix>` computing a local the helper returns, then read under its own
/// name: `local conn; conn = signal:Connect(function() conn:Disconnect() end)`
/// before `trove:Add(conn)`, for a helper ending `return conn`. The call
/// declares that local: `local conn = helper(args)`, or stands alone when
/// nothing reads it. The helper's closures keep their own `conn` then, so
/// no closure may write the local, the prefix's included, and where the
/// prefix's closures capture it, no later statement either. Without them,
/// a later write is the caller's own (`v = IsFinite(x)` after `local v =
/// IsFinite(x)` in an `and` chain).
fn match_returned_local(
    stmts: &[Statement],
    i: usize,
    d: usize,
    t: &Target,
    current_func: Option<FnPtr>,
    last_occ: &mut Liveness,
    // The site local the prefix alone binds the returned local to, where
    // [`prefix_may_unify`] tells: `Some(None)` when it binds none.
    hint: Option<&Option<RcLocal>>,
    // `stmts[i..d]`, shared by the plain forms.
    site: &SitePrefix,
    // A copy of another length than the pattern, which only a
    // specialization matches.
    specialized: bool,
) -> Option<Hit> {
    let prefix = &stmts[i..d];
    if t.falls_off || prefix.is_empty() || block_has_return(prefix) {
        return None;
    }
    let Some(Statement::Return(ret)) = t.pat.last() else { return None };
    if !matches!(ret.values.as_slice(), [RValue::Local(_)]) {
        return None;
    }
    let declared = prefix.iter().filter_map(|statement| match statement {
        Statement::Assign(assign) if assign.prefix => Some(assign.left.iter()),
        _ => None,
    }).flatten().filter_map(|left| left.as_local());
    // What may write a candidate after the prefix defines it: the closures
    // the prefix makes, and the statements after it, where the tail index
    // shows the candidate at all. Each read once a candidate needs it.
    let mut closure_written: Option<FxHashSet<RcLocal>> = None;
    let mut written_after: Option<FxHashSet<RcLocal>> = None;
    for local in declared {
        if hint.is_some_and(|hint| hint.as_ref() != Some(local)) {
            continue;
        }
        let in_closures = closure_written.get_or_insert_with(|| {
            let mut written = FxHashSet::default();
            closure_writes(prefix, &mut written);
            written
        });
        if in_closures.contains(local) {
            continue;
        }
        let read_later = tail_has_live(last_occ, stmts, i, d, &FxHashSet::from_iter([local.clone()]));
        if read_later
            && closures_capture_any(prefix, std::slice::from_ref(local))
            && written_after
                .get_or_insert_with(|| {
                    let mut written = FxHashSet::default();
                    collect_written(&stmts[d..], &mut written);
                    written
                })
                .contains(local)
        {
            continue;
        }
        let result = RcLocal::default();
        let store: Statement = Assign::new(vec![result.clone().into()], vec![RValue::Local(local.clone())]).into();
        let len = canon_top_len_of(prefix.iter().chain(std::iter::once(&store)), true);
        if specialized == (len == t.pat.len()) {
            continue;
        }
        let Some(u) = site.unify_store(t, store, current_func) else {
            continue;
        };
        let mut others = u.callee_locals.clone();
        others.remove(local);
        if u.result.as_ref() != Some(&result) || tail_has_live(last_occ, stmts, i, d, &others) {
            continue;
        }
        let results = if read_later { vec![local.clone()] } else { Vec::new() };
        return Some(Hit::call(t, d - i, u, results));
    }
    None
}

/// Own-local result (Luau's move elision): a value helper some leaves of
/// which return its own prefix local `L` (`local v = E; if v then return v
/// end; ...; return x`). Luau computes `L` in the result's register, so such
/// a leaf has nothing to store, and the site is the prefix declaring the
/// result itself, then the value branch storing into it on the other paths:
/// `local R = E'; if not R then ... R = x' end`. Unified with `L` bound to
/// `R`, each `return L` leaf standing for its block without it
/// ([`Bindings::elide`]); rebuilt as `local R = f(args)`. No closure of the
/// window may capture `R`, which lives on after it as the helper's `L`
/// does not.
fn match_own_local_value(
    stmts: &[Statement],
    i: usize,
    d: usize,
    t: &Target,
    current_func: Option<FnPtr>,
    is_func_body_top: bool,
    last_occ: &mut Liveness,
) -> Option<Hit> {
    if narrow_prefix_only() || t.falls_off || !t.returns.is_empty() || t.prefix_len == 0 {
        return None;
    }
    let Some(Statement::If(_)) = t.pat.last() else { return None };
    let mut leaves = Vec::new();
    value_leaves(&t.pat, &mut leaves);
    // The prefix's own local a leaf returns, and where it is declared.
    let (k, own) = t.pat[..t.prefix_len].iter().enumerate().find_map(|(k, statement)| match statement {
        Statement::Assign(assign) if assign.prefix && assign.left.len() == 1 => match &assign.left[0] {
            LValue::Local(local) if leaves.iter().any(|leaf| matches!(leaf, RValue::Local(l) if l == local)) => Some((k, local.clone())),
            _ => None,
        },
        _ => None,
    })?;
    let at = nth_effective_index(stmts, i, k)?;
    let Statement::Assign(declaration) = &stmts[at] else { return None };
    let (true, [LValue::Local(r)]) = (declaration.prefix, declaration.left.as_slice()) else { return None };
    let prefix = &stmts[i..d];
    if at >= d || block_has_return(prefix) {
        return None;
    }
    let kc = t.pat.len();
    let max_w = raw_width_for_effective(stmts, d, t.pat_raw_len + 1);
    let mut site: Option<Site> = None;
    let mut ambiguous = false;
    for w in kc.saturating_sub(t.prefix_len).max(1)..=max_w {
        if is_func_body_top && i == 0 && d + w == stmts.len() {
            continue;
        }
        let region = &stmts[d..d + w];
        if canon_top_len_of(prefix.iter().chain(region), true) != kc || block_has_return(region) {
            continue;
        }
        let mut union: Vec<Statement> = Vec::with_capacity(prefix.len() + w);
        union.extend_from_slice(prefix);
        union.extend_from_slice(region);
        if !charge_window(t, &union) {
            break;
        }
        let cwin = canon_recurse(canon_top(&union, true), true);
        let seed = Bindings { result: Some(r.clone()), elide: Some(own.clone()), ..Bindings::default() };
        let Some(mut u) = try_unify_seeded(t, &cwin, current_func, seed) else { continue };
        // `R` is the helper's `L`, the call's result now, alive after it.
        if u.result.as_ref() != Some(r) || !u.callee_locals.remove(r) || closures_capture_any(&stmts[i..d + w], std::slice::from_ref(r)) {
            continue;
        }
        if !tail_has_live(last_occ, stmts, i, d + w, &u.callee_locals) {
            record_site(&mut site, &mut ambiguous, w, &u, None);
        }
    }
    if ambiguous {
        return None;
    }
    let site = site?;
    Some(Hit { mode: "site_own_local", ..Hit::call(t, (d - i) + site.width, site.unified, vec![r.clone()]) })
}

/// The locals the closures `stmts` create write, at any depth.
fn closure_writes(stmts: &[Statement], out: &mut FxHashSet<RcLocal>) {
    for statement in stmts {
        statement.traverse_rvalues_ref(&mut |value| {
            if let RValue::Closure(closure) = value {
                collect_written(&closure.function.0.lock().body.0, out);
            }
        });
        match statement {
            Statement::If(branch) => {
                closure_writes(&branch.then_block.lock().0, out);
                closure_writes(&branch.else_block.lock().0, out);
            }
            Statement::While(node) => closure_writes(&node.block.lock().0, out),
            Statement::Repeat(node) => closure_writes(&node.block.lock().0, out),
            Statement::NumericFor(node) => closure_writes(&node.block.lock().0, out),
            Statement::GenericFor(node) => closure_writes(&node.block.lock().0, out),
            _ => {}
        }
    }
}

/// `<prefix>; S` where SSA folded the value branch into the one statement
/// `S` that uses it: `local n = tonumber(x); obj:SetAttribute("K", not n
/// and 4 or math.clamp(...))`. The helper's leading statements may run where
/// the value is evaluated only when nothing observable precedes it in `S`
/// and it is evaluated on every path (`visit_leading_values`); the prefix
/// locals must then be read nowhere else. `S` gets the call in that place.
fn match_embedded_value(
    stmts: &[Statement],
    i: usize,
    d: usize,
    t: &Target,
    current_func: Option<FnPtr>,
    is_func_body_top: bool,
    last_occ: &mut Liveness,
    // `stmts[i..d]`, shared by the plain forms.
    site: &SitePrefix,
) -> Option<Hit> {
    let prefix = &stmts[i..d];
    if t.falls_off || prefix.is_empty() || block_has_return(prefix) || (is_func_body_top && i == 0 && d + 1 == stmts.len()) {
        return None;
    }
    // Only a value of the kind the pattern returns can match it. A helper
    // handing back a parameter it reads nowhere else constrains nothing
    // there: any value would match (`mark(label, value)` making the callee
    // `mark` itself `(mark("x", mark))(...)`).
    let Some(Statement::Return(ret)) = t.pat.last() else { return None };
    let [pattern_value] = ret.values.as_slice() else { return None };
    if let RValue::Local(local) = pattern_value
        && t.params.contains(local)
        && count_local_reads(&t.pat, local) == 1
    {
        return None;
    }
    let root = value_kind(pattern_value);
    let result = RcLocal::default();
    let nil_store: Statement = Assign::new(vec![result.clone().into()], vec![RValue::Literal(Literal::Nil)]).into();
    if canon_top_len_of(prefix.iter().chain(std::iter::once(&nil_store)), true) != t.pat.len() {
        return None;
    }
    let mut host = stmts[d].clone();
    let mut found = None;
    let mut replaced = 0;
    // The call runs the helper's statements after every value `S` evaluated
    // before its place, which the prefix ran before: none of those may see a
    // difference. A local the prefix writes, a cell a call in it may write,
    // and a global or field whose lookup may observe the prefix's effects
    // (`dispatch = new; dispatch(f())` is not `dispatch(helper())`). Method
    // lookup follows the arguments, so it is not an earlier value here.
    // Each read once a value needs it.
    let prefix_writes = std::cell::OnceCell::new();
    let prefix_runs_code = std::cell::OnceCell::new();
    let prefix_lookup_conflict = std::cell::OnceCell::new();
    let writes = || {
        prefix_writes.get_or_init(|| {
            let mut written = FxHashSet::default();
            collect_written(prefix, &mut written);
            written
        })
    };
    let runs_code = || *prefix_runs_code.get_or_init(|| prefix_has_order_dependency(prefix, &|_| false));
    let conflicts_with_lookup = || *prefix_lookup_conflict.get_or_init(|| {
        prefix_has_order_dependency(prefix, &|local| !t.captures.uncaptured(local))
            || writes().iter().any(|local| !t.captures.uncaptured(local))
    });
    let function = current_func.map(|function| function as usize);
    let register = |local: &RcLocal| t.captures.register_of(local, function);
    let mut inert = false;
    let changed_by_prefix = |read: &Earlier| match read {
        Earlier::Value(RValue::Literal(_)) => false,
        Earlier::Value(value @ RValue::Local(local)) => {
            writes().contains(local) || (runs_code() && !t.captures.stable_at(value, function))
        }
        // A constant import is resolved when the script loads; any other
        // lookup can run an `__index` the prefix may change.
        Earlier::Value(value) => !t.captures.constant_import(value) && conflicts_with_lookup(),
    };
    visit_leading_values(&mut host, &register, &mut |value, evaluated_before, spread| {
        if value_kind(value) != root || evaluated_before.iter().any(&changed_by_prefix) {
            return false;
        }
        // A local of the function's registers is read when the operation
        // using it runs, after its other operands (`cache + hook()`): where
        // one of them may change it, the call, run first, gives another value.
        if let RValue::Local(local) = value
            && register(local)
            && crate::evaluation_order::region_late_read_conflict(&stmts[d..=d], local, &t.captures.may_change(local))
        {
            return false;
        }
        // Where every result is taken, the call must give as many as the
        // value it replaces: a helper returning `(find(...))` is one value,
        // the inlined `find(...)` in `local a, b = ...` two.
        if spread.takes_all(value) != (spread != Spread::One && is_multiple(pattern_value)) {
            return false;
        }
        let store = Assign::new(vec![result.clone().into()], vec![value.clone()]).into();
        let Some(u) = site.unify_store(t, store, current_func) else {
            return false;
        };
        if u.result.as_ref() != Some(&result) || u.callee_locals.contains(&result) {
            return false;
        }
        // A site keeping one result where all are taken keeps it so: the
        // copy gave one value, and a helper not proven single-valued
        // (`return table.clone(t)` on another path) may give more.
        let wrap = spread != Spread::One
            && !t.single_valued
            && matches!(value, RValue::Select(Select::Call(_) | Select::MethodCall(_)));
        replaced = value_nodes(value).saturating_sub(u.args.iter().map(value_nodes).sum());
        inert = evaluated_before.iter().all(|read| match read {
            Earlier::Value(RValue::Literal(_)) => true,
            Earlier::Value(value @ RValue::Local(_)) => t.captures.stable_at(value, function),
            Earlier::Value(value) => t.captures.constant_import(value),
        });
        *value = hosted_call(t, u.args.clone(), wrap);
        found = Some(u);
        true
    });
    let u = found?;
    // The helper's locals are gone with the prefix: `S` may neither read nor
    // write them anywhere, its nested blocks included.
    let mut host_locals = FxHashSet::default();
    collect_reads(std::slice::from_ref(&host), &mut host_locals);
    collect_written(std::slice::from_ref(&host), &mut host_locals);
    if !host_locals.is_disjoint(&u.callee_locals) || tail_has_live(last_occ, stmts, i, d + 1, &u.callee_locals) {
        return None;
    }
    Some(Hit { host: Some(host), partial: Some(replaced), host_inert: inert, mode: "site_embedded", ..Hit::call(t, d + 1 - i, u, Vec::new()) })
}

/// [`Target::hosted`]: the `V` of a `return V` pattern, when it pins its
/// copies down: not a parameter handed back as it is (any value would
/// match it), and no smaller than the expression helpers' floor
/// (`expr_deinline::NODE_COUNT_FLOOR`), a function literal counted with
/// its body ([`value_nodes`]).
fn hosted_pattern(t: &Target) -> Option<RValue> {
    if t.kind != TKind::Value || t.loop_exit_at.is_some() || !t.returns.is_empty() {
        return None;
    }
    // A parameter written here is written by a function literal of `V`
    // (`return function() name = name or "x" end`), whose copy captures a
    // local of its own ([`private_to_copy`]).
    let [Statement::Return(ret)] = t.pat.as_slice() else { return None };
    let [value] = ret.values.as_slice() else { return None };
    if matches!(value, RValue::Local(local) if t.params.contains(local))
        || matches!(value, RValue::VarArg(_) | RValue::Select(Select::VarArg(_)))
    {
        return None;
    }
    // Below the floor, line evidence admits it, and only the saving gate
    // of the matcher applies.
    (t.evidence || value_nodes(value) >= crate::expr_deinline::NODE_COUNT_FLOOR).then(|| value.clone())
}

/// How many statements `stmts` hold, those of their nested blocks too: the
/// most a copy taking every branch it reaches whole can spread to.
fn statements_spread(stmts: &[Statement]) -> usize {
    stmts.iter().map(|statement| 1 + nested_blocks(statement).iter().map(|block| statements_spread(&block.lock().0)).sum::<usize>()).sum()
}

/// The value a value helper that may specialize returns last, after
/// statements returning nothing (`return { ... }` after `local text =
/// "Gift Box"; if count ~= 1 then text ..= "es" end`): given constants,
/// its copy may be that value alone, in place ([`match_hosted_value`]).
fn specialized_host(t: &Target) -> Option<&RValue> {
    // The copy is the value alone: every statement before it folded away.
    if t.kind != TKind::Value || t.loop_exit_at.is_some() || !t.returns.is_empty() || !may_specialize(t) || t.specialized_floor > 1 {
        return None;
    }
    let (Statement::Return(ret), prefix) = t.pat.split_last()? else { return None };
    match ret.values.as_slice() {
        [value] if !prefix.is_empty() && !block_has_return(prefix) => Some(value),
        _ => None,
    }
}

/// `if c then return a else return b end`, one value each, nested alike,
/// after statements returning nothing, as the pattern returning its
/// `and`/`or` value a copy taking one value is, with the parameters it
/// takes as truthy ([`Target::select_truthy`]). Canon keeps such a select
/// a statement where an arm returns a call, all of whose results the
/// helper gives, or a parameter, whose truth it cannot know.
fn select_return(pattern: &[Statement], params: &FxHashSet<RcLocal>) -> Option<(Vec<Statement>, Vec<RcLocal>)> {
    fn select(pattern: &[Statement], params: &FxHashSet<RcLocal>) -> Option<RValue> {
        let [Statement::If(branch)] = pattern else { return None };
        let arm = |block: &Block| {
            let real: Vec<Statement> = block.0.iter().filter(|s| !matches!(s, Statement::Empty(_))).cloned().collect();
            match real.as_slice() {
                [Statement::Return(ret)] if ret.values.len() == 1 => Some(ret.values[0].clone()),
                nested => select(nested, params),
            }
        };
        let (then_value, else_value) = (arm(&branch.then_block.lock())?, arm(&branch.else_block.lock())?);
        let parameter = |value: &RValue| matches!(value, RValue::Local(local) if params.contains(local));
        crate::select_value::select_value_assuming(&mut branch.condition.clone(), then_value, else_value, &parameter)
    }
    // `c and p or q` is `if c then p else q` only where `p` is truthy.
    fn truthy(value: &RValue, params: &FxHashSet<RcLocal>, out: &mut Vec<RcLocal>) {
        if let RValue::Binary(or) = value
            && or.operation == BinaryOperation::Or
            && let RValue::Binary(and) = or.left.as_ref()
            && and.operation == BinaryOperation::And
            && let RValue::Local(param) = and.right.as_ref()
            && params.contains(param)
        {
            out.push(param.clone());
        }
        value.visit_rvalues(&mut |child| {
            truthy(child, params, out);
            true
        });
    }
    let (last, prefix) = pattern.split_last()?;
    if block_has_return(prefix) {
        return None;
    }
    let value = select(std::slice::from_ref(last), params)?;
    let mut needed = Vec::new();
    truthy(&value, params, &mut needed);
    Some((prefix.iter().cloned().chain([Return::new(vec![value]).into()]).collect(), needed))
}

/// The nodes of `value`, a function literal's body included: the size of
/// the code a call stands for.
fn value_nodes(value: &RValue) -> usize {
    match value {
        RValue::Closure(closure) => 1 + closure.function.0.lock().body.0.iter().map(dbg_stmt_node_count).sum::<usize>(),
        _ => {
            let mut nodes = 1;
            value.visit_rvalues(&mut |child| {
                nodes += value_nodes(child);
                true
            });
            nodes
        }
    }
}

/// Expression mode: the copy of a value helper whose whole body is `return
/// V` ([`Target::hosted`]) is `V` itself, evaluated in place in the
/// statement at `anchor` (`state.Lifetime = jit(state.Lifetime)`,
/// `print(toCF(keys[3]).Position)`, `self.a = bindSelf(self, self.a)`,
/// `onCancel(finalize(reject))`). Nothing moves but the arguments, which
/// the call evaluates before the body as Luau did (`finish_unified`'s
/// hoist proof). A copy Lua evaluates first in its statement
/// ([`visit_leading_values`]), after nothing a moved temp could change,
/// may also take in the temps Luau made for its arguments and a store's
/// address right before the statement ([`absorb_arguments`]); one anywhere
/// else keeps them. A store of the whole value into a local the caller has
/// waits for the assignment phase, as [`match_assigned_value`] does. The
/// call must save what the expression helpers' floor asks
/// (`expr_deinline::NET_SAVING_FLOOR`).
fn match_hosted_value(
    stmts: &[Statement],
    i: usize,
    anchor: usize,
    t: &Target,
    canon_cache: &mut CanonCache,
    current_func: Option<FnPtr>,
) -> Option<Hit> {
    // A helper whose constant arguments leave only the value it returns
    // last matches as that value specialized ([`specialized_host`]).
    let specialized = t.hosted.is_none();
    let pattern = match &t.hosted {
        Some(pattern) => pattern,
        None => specialized_host(t)?,
    };
    let statement = stmts.get(anchor)?;
    if canon_cache.kinds(statement) & kind_bit(pattern) == 0 {
        return None;
    }
    let kind = value_kind(pattern);
    // No copy to build where no value of the statement has the pattern's
    // shape (the walk does not enter function bodies, as the visits below
    // do not).
    let shaped = |value: &RValue| {
        value_kind(value) == kind && (specialized || unify_returned_value(&t.ctx(), pattern, value, &mut Bindings::default()).is_ok())
    };
    if !holds_shape(statement, &shaped) {
        return None;
    }
    let function = current_func.map(|function| function as usize);
    let register = |local: &RcLocal| t.captures.register_of(local, function);
    let unchanged = |value: &Earlier| {
        let Earlier::Value(value) = value;
        t.captures.stable_at(value, function) || t.captures.unchanged_by_calls(value)
    };
    // The whole value stored into a local the caller has (`r = V`).
    let whole_store = |host: &Statement| match host {
        Statement::Assign(assign)
            if !assign.prefix && assign.right.len() == 1 && assign.left.iter().all(|left| matches!(left, LValue::Local(_))) =>
        {
            Some(&assign.right[0] as *const RValue)
        }
        _ => None,
    };
    let placeholder = RcLocal::default();
    let try_value = |value: &RValue, spread: Spread, whole: Option<*const RValue>| -> Option<(Unified, bool, usize)> {
        if value_kind(value) != kind || (!t.assigns && whole == Some(value as *const RValue)) {
            return None;
        }
        if !charge_unify(t, &[]) || !shaped(value) {
            return None;
        }
        let wrap = hosted_spread(t, pattern, value, spread)?;
        let result = RcLocal::default();
        let window = [Statement::Assign(Assign::new(vec![LValue::Local(result.clone())], vec![value.clone()]))];
        let u = if specialized { try_unify_specialized_site(t, &window, current_func)? } else { try_unify_site(t, &window, current_func)? };
        let argument_nodes: usize = u.args.iter().map(value_nodes).sum();
        let nodes = value_nodes(value);
        // Where line evidence admits the helper, the call (itself, its
        // callee and its arguments) need only be no larger than the copy.
        let saves = if t.evidence { nodes >= 2 + argument_nodes } else { nodes >= 1 + argument_nodes + crate::expr_deinline::NET_SAVING_FLOOR };
        // The copy's own locals are the parameters its function literals
        // write, which the call passes ([`private_to_copy`]).
        let written_only = u.callee_locals.iter().all(|local| {
            u.written.iter().any(|&at| matches!(&u.args[at], RValue::Local(arg) if arg == local))
        });
        if u.result.as_ref() != Some(&result) || !written_only || !saves {
            return None;
        }
        Some((u, wrap, nodes - argument_nodes))
    };
    // First the copy Lua evaluates first, which may take in the temps
    // before the statement.
    let mut found: Option<(Unified, bool, usize)> = None;
    let mut host = statement.clone();
    let whole = whole_store(&host);
    let (mut leading, mut absorbs) = (false, false);
    visit_leading_values(&mut host, &register, &mut |value, evaluated_before, spread| {
        let Some(matched) = try_value(value, spread, whole) else { return false };
        leading = true;
        absorbs = evaluated_before.iter().all(unchanged);
        found = Some(matched);
        *value = RValue::Local(placeholder.clone());
        true
    });
    if found.is_none() {
        host = statement.clone();
        let whole = whole_store(&host);
        visit_value_slots(&mut host, &mut |value, spread| {
            let Some((u, wrap, nodes)) = try_value(value, spread, whole) else { return false };
            *value = hosted_call(t, u.args.clone(), wrap);
            found = Some((u, wrap, nodes));
            true
        });
    }
    let (u, wrap, nodes) = found?;
    // Where a temp moved in could change what the statement read before
    // the copy, the call takes the arguments as they stand.
    if leading && !absorbs {
        fill_placeholder(&mut host, &placeholder, hosted_call(t, u.args.clone(), wrap));
    }
    let placeholder = (leading && absorbs).then_some((placeholder, wrap));
    let mode = if leading { "site_hosted_leading" } else { "site_hosted" };
    Some(Hit { host: Some(host), placeholder, mode, partial: Some(nodes), ..Hit::call(t, anchor + 1 - i, u, Vec::new()) })
}

/// The uniform-cell return: a helper every leaf of which returns the outer
/// local `cell` (`return ignoreList`), matched as the body its call runs
/// for no result (`hit`, a discard target's), and the statement right
/// after the copy reading `cell` first of all it evaluates, after only
/// values no call can change (`FindPartOnRayWithIgnoreList(ray,
/// ignoreList)`): that read gets the value the call returns, the one the
/// copy left in `cell`. Rebuilt as that statement with the call there
/// (`...(ray, getIgnoreList())`), the copy's body run after those values;
/// before one that may see a change, the copy stays the call statement it
/// is (`refill(a, 3); print(tag, list[1])`). A
/// register Luau reads only when an operation runs, after a value that may
/// change it, would see another value: refused. Where all of the results
/// are taken, only a `single_valued` helper's call stands for the read.
fn host_returned_cell(stmts: &[Statement], i: usize, mut hit: Hit, t: &Target, current_func: Option<FnPtr>) -> Result<Hit, Hit> {
    let Some(cell) = t.returns_cell.as_ref() else { return Err(hit) };
    // A plain call statement, the copy ending where the window does.
    if hit.host.is_some() || hit.tail_ret.is_some() || !hit.results.is_empty() || hit.assign {
        return Err(hit);
    }
    let Some(at) = nth_effective_index(stmts, i + hit.consume, 0) else { return Err(hit) };
    let function = current_func.map(|function| function as usize);
    if t.captures.register_of(cell, function)
        && crate::evaluation_order::region_late_read_conflict(&stmts[at..=at], cell, &t.captures.may_change(cell))
    {
        return Err(hit);
    }
    let register = |local: &RcLocal| t.captures.register_of(local, function);
    let unchanged = |value: &Earlier| {
        let Earlier::Value(value) = value;
        t.captures.stable_at(value, function) || t.captures.unchanged_by_calls(value)
    };
    let placeholder = RcLocal::default();
    let mut host = stmts[at].clone();
    let mut taken: Option<bool> = None;
    visit_leading_values(&mut host, &register, &mut |value, evaluated_before, spread| {
        if !matches!(value, RValue::Local(read) if read == cell) {
            return false;
        }
        if spread == Spread::One || t.single_valued {
            taken = Some(evaluated_before.iter().all(unchanged));
            *value = RValue::Local(placeholder.clone());
        }
        // The first read of the cell decides: a later one ran after it.
        true
    });
    // The copy's body moves past everything the statement evaluates before
    // the read: none of it may see a change the body makes. Otherwise the
    // copy is the plain call statement, before the statement as it stands.
    if taken != Some(true) {
        return Err(hit);
    }
    hit.placeholder = Some((placeholder, false));
    hit.consume = at + 1 - i;
    hit.host = Some(host);
    hit.partial = Some(1);
    hit.mode = "site_returned_cell";
    Ok(hit)
}

/// Whether some value `statement` evaluates (its own, function bodies
/// aside) passes `shaped`: a cheap gate before any copy is built.
fn holds_shape(statement: &Statement, shaped: &dyn Fn(&RValue) -> bool) -> bool {
    fn walk(value: &RValue, shaped: &dyn Fn(&RValue) -> bool) -> bool {
        shaped(value) || !value.visit_rvalues(&mut |child| !walk(child, shaped))
    }
    match statement {
        Statement::Assign(_)
        | Statement::Call(_)
        | Statement::MethodCall(_)
        | Statement::Return(_)
        | Statement::If(_)
        | Statement::While(_)
        | Statement::NumericFor(_)
        | Statement::GenericFor(_) => !visit_stmt_rvalues(statement, &mut |value| !walk(value, shaped)),
        _ => false,
    }
}

/// Whether a call of `t` can stand where its copy `site` stood, taking
/// `spread` of its results, and whether it then needs `(...)` to keep one.
/// Luau inlines a call taking all of its results only when the helper is
/// `single_valued`: a copy there is a copy only then. A helper returning a
/// call gives all of that call's results, so it never is: a copy of it
/// takes one result (`(V)`, or an operand) or as many as a store needs.
/// One returning another value gives one.
fn hosted_spread(t: &Target, pattern: &RValue, site: &RValue, spread: Spread) -> Option<bool> {
    match (is_multiple(pattern), site) {
        (true, RValue::Call(_) | RValue::MethodCall(_)) => (spread != Spread::Values).then_some(false),
        (true, RValue::Select(Select::Call(_) | Select::MethodCall(_))) => Some(spread != Spread::One),
        (true, _) => None,
        // A call the helper truncates stands for a site call only where one
        // of its values is taken.
        (false, RValue::Call(_) | RValue::MethodCall(_)) if matches!(pattern, RValue::Select(_)) => {
            (spread == Spread::One).then_some(false)
        }
        (false, _) => (spread == Spread::One || t.single_valued).then_some(false),
    }
}

/// The rebuilt call of a hosted copy, `(f(args))` where it must keep one
/// result.
fn hosted_call(t: &Target, mut args: Vec<RValue>, wrap: bool) -> RValue {
    fill_left_out(&mut args, t.read_arity());
    let mut call = Call::new(RValue::Local(t.f_local.clone()), args).reconstructed(crate::call_origins::Kind::StatementDeinline);
    call.one_result = t.single_valued;
    if wrap { RValue::Select(Select::Call(call)) } else { RValue::Call(call) }
}

/// A rebuilt call where a prefix stands (`f().x`, `f():m()`, `f()()`) as
/// the one-result select the lifter writes there, which prints without
/// parentheses: a call takes one value there either way.
fn select_prefix_calls(statement: &mut Statement) {
    fn selected(prefix: &mut RValue) {
        if matches!(prefix, RValue::Call(call) if call.rebuilt.is_some()) {
            let RValue::Call(call) = std::mem::replace(prefix, RValue::Literal(Literal::Nil)) else { unreachable!() };
            *prefix = RValue::Select(Select::Call(call));
        }
    }
    fn walk(value: &mut RValue) {
        match value {
            RValue::Index(index) => selected(&mut index.left),
            RValue::Call(call) | RValue::Select(Select::Call(call)) => selected(&mut call.value),
            RValue::MethodCall(call) | RValue::Select(Select::MethodCall(call)) => selected(&mut call.value),
            _ => {}
        }
        value.visit_rvalues_mut(&mut |child| {
            walk(child);
            true
        });
    }
    match statement {
        Statement::Call(call) => selected(&mut call.value),
        Statement::MethodCall(call) => selected(&mut call.value),
        Statement::Assign(assign) => {
            for left in &mut assign.left {
                if let LValue::Index(index) = left {
                    selected(&mut index.left);
                }
            }
        }
        _ => {}
    }
    visit_stmt_rvalues_mut(statement, &mut |value| {
        walk(value);
        true
    });
}

/// Puts `value` in place of the read of `placeholder` in `statement`.
fn fill_placeholder(statement: &mut Statement, placeholder: &RcLocal, value: RValue) {
    fn fill(slot: &mut RValue, placeholder: &RcLocal, value: &mut Option<RValue>) -> bool {
        if matches!(slot, RValue::Local(local) if local == placeholder) {
            *slot = value.take().expect("one placeholder");
            return true;
        }
        let mut done = false;
        slot.visit_rvalues_mut(&mut |child| {
            done = fill(child, placeholder, value);
            !done
        });
        done
    }
    let mut value = Some(value);
    visit_stmt_rvalues_mut(statement, &mut |slot| !fill(slot, placeholder, &mut value));
    debug_assert!(value.is_none(), "the placeholder was filled");
}

/// Every value Lua evaluates in `statement`, outermost first, offered to
/// `visit` with how many results its place takes, until `visit` takes one.
/// Function bodies are not entered: they run where they are called, and
/// are scanned as functions of their own.
fn visit_value_slots(statement: &mut Statement, visit: &mut impl FnMut(&mut RValue, Spread) -> bool) -> bool {
    fn value(slot: &mut RValue, spread: Spread, visit: &mut impl FnMut(&mut RValue, Spread) -> bool) -> bool {
        if visit(slot, spread) {
            return true;
        }
        match slot {
            RValue::Call(call) | RValue::Select(Select::Call(call)) => {
                value(&mut call.value, Spread::One, visit) || list(&mut call.arguments, Spread::Values, visit)
            }
            RValue::MethodCall(call) | RValue::Select(Select::MethodCall(call)) => {
                value(&mut call.value, Spread::One, visit) || list(&mut call.arguments, Spread::Values, visit)
            }
            RValue::Table(table) => {
                let last = table.0.len();
                table.0.iter_mut().enumerate().any(|(at, (key, item))| {
                    let spread = if key.is_none() && at + 1 == last { Spread::Values } else { Spread::One };
                    key.as_mut().is_some_and(|key| value(key, Spread::One, visit)) || value(item, spread, visit)
                })
            }
            RValue::Closure(_) => false,
            other => {
                let mut taken = false;
                other.visit_rvalues_mut(&mut |child| {
                    taken = value(child, Spread::One, visit);
                    !taken
                });
                taken
            }
        }
    }
    fn list(values: &mut [RValue], last: Spread, visit: &mut impl FnMut(&mut RValue, Spread) -> bool) -> bool {
        let count = values.len();
        values.iter_mut().enumerate().any(|(at, slot)| value(slot, if at + 1 == count { last } else { Spread::One }, visit))
    }
    match statement {
        Statement::Assign(assign) if !assign.parallel => {
            let last = if assign.left.len() > assign.right.len() { Spread::Store } else { Spread::One };
            assign.left.iter_mut().any(|left| match left {
                LValue::Index(index) => value(&mut index.left, Spread::One, visit) || value(&mut index.right, Spread::One, visit),
                _ => false,
            }) || list(&mut assign.right, last, visit)
        }
        Statement::Call(call) => value(&mut call.value, Spread::One, visit) || list(&mut call.arguments, Spread::Values, visit),
        Statement::MethodCall(call) => {
            value(&mut call.value, Spread::One, visit) || list(&mut call.arguments, Spread::Values, visit)
        }
        Statement::Return(ret) => list(&mut ret.values, Spread::Values, visit),
        Statement::If(branch) => value(&mut branch.condition, Spread::One, visit),
        Statement::While(node) => value(&mut node.condition, Spread::One, visit),
        Statement::NumericFor(node) => {
            value(&mut node.initial, Spread::One, visit)
                || value(&mut node.limit, Spread::One, visit)
                || value(&mut node.step, Spread::One, visit)
        }
        Statement::GenericFor(node) => list(&mut node.right, Spread::Store, visit),
        _ => false,
    }
}

/// Offers `visit` each value of `statement` that Lua evaluates on every path
/// before anything observable happens in it, outermost first and in
/// evaluation order, until `visit` takes one (and returns `true`). Local
/// reads, literals and import paths are not observable; a store's address
/// comes before the values it stores, except a `register` local, which the
/// store reads when it runs. `visit` also gets the reads already evaluated at
/// that point (`Earlier`).
fn visit_leading_values(
    statement: &mut Statement,
    register: &dyn Fn(&RcLocal) -> bool,
    visit: &mut impl FnMut(&mut RValue, &[Earlier], Spread) -> bool,
) -> bool {
    #[derive(PartialEq)]
    enum Flow {
        Taken,
        Clear,
        Blocked,
    }
    fn walk(
        value: &mut RValue,
        spread: Spread,
        visit: &mut impl FnMut(&mut RValue, &[Earlier], Spread) -> bool,
        before: &mut Vec<Earlier>,
    ) -> Flow {
        if visit(value, before, spread) {
            return Flow::Taken;
        }
        match value {
            RValue::Literal(_) | RValue::Local(_) | RValue::Global(_) => {
                before.push(Earlier::Value(value.clone()));
                Flow::Clear
            }
            RValue::Index(index) if is_import_path(&index.left) && matches!(*index.right, RValue::Literal(_)) => {
                before.push(Earlier::Value(value.clone()));
                Flow::Clear
            }
            RValue::Binary(binary) if matches!(binary.operation, BinaryOperation::And | BinaryOperation::Or) => {
                match walk(&mut binary.left, Spread::One, visit, before) {
                    Flow::Taken => Flow::Taken,
                    _ => Flow::Blocked,
                }
            }
            RValue::IfExpression(select) => match walk(&mut select.condition, Spread::One, visit, before) {
                Flow::Taken => Flow::Taken,
                _ => Flow::Blocked,
            },
            RValue::Unary(unary) if unary.operation == UnaryOperation::Not => walk(&mut unary.value, Spread::One, visit, before),
            RValue::MethodCall(call) | RValue::Select(Select::MethodCall(call)) => {
                match walk_method(&mut call.value, &mut call.arguments, visit, before) {
                    Flow::Taken => Flow::Taken,
                    _ => Flow::Blocked,
                }
            }
            RValue::Call(call) | RValue::Select(Select::Call(call)) => {
                match walk_call(&mut call.value, &mut call.arguments, visit, before) {
                    Flow::Taken => Flow::Taken,
                    _ => Flow::Blocked,
                }
            }
            RValue::Select(_) | RValue::Index(_) | RValue::Binary(_) | RValue::Unary(_) => {
                let mut flow = Flow::Clear;
                value.visit_rvalues_mut(&mut |child| {
                    flow = walk(child, Spread::One, visit, before);
                    flow == Flow::Clear
                });
                if flow == Flow::Taken { Flow::Taken } else { Flow::Blocked }
            }
            _ => Flow::Blocked,
        }
    }
    // A list whose last value stands at `last`, the others at `Spread::One`.
    fn walk_all<'a>(
        values: impl IntoIterator<Item = &'a mut RValue>,
        last: Spread,
        visit: &mut impl FnMut(&mut RValue, &[Earlier], Spread) -> bool,
        before: &mut Vec<Earlier>,
    ) -> Flow {
        let mut values = values.into_iter().peekable();
        while let Some(value) = values.next() {
            let spread = if values.peek().is_none() { last } else { Spread::One };
            match walk(value, spread, visit, before) {
                Flow::Clear => {}
                flow => return flow,
            }
        }
        Flow::Clear
    }
    fn walk_call(
        callee: &mut RValue,
        arguments: &mut [RValue],
        visit: &mut impl FnMut(&mut RValue, &[Earlier], Spread) -> bool,
        before: &mut Vec<Earlier>,
    ) -> Flow {
        match walk(callee, Spread::One, visit, before) {
            Flow::Clear => walk_all(arguments, Spread::Values, visit, before),
            flow => flow,
        }
    }
    fn walk_method(
        receiver: &mut RValue,
        arguments: &mut [RValue],
        visit: &mut impl FnMut(&mut RValue, &[Earlier], Spread) -> bool,
        before: &mut Vec<Earlier>,
    ) -> Flow {
        walk_call(receiver, arguments, visit, before)
    }
    let mut before = Vec::new();
    let flow = match statement {
        Statement::Assign(assign) if !assign.parallel => {
            let last = if assign.left.len() > assign.right.len() { Spread::Store } else { Spread::One };
            let mut addresses = Vec::new();
            for lhs in &mut assign.left {
                if let LValue::Index(index) = lhs {
                    for address in [&mut *index.left, &mut *index.right] {
                        if !matches!(address, RValue::Local(local) if register(local)) {
                            addresses.push(address);
                        }
                    }
                }
            }
            match walk_all(addresses, Spread::One, visit, &mut before) {
                Flow::Clear => walk_all(&mut assign.right, last, visit, &mut before),
                flow => flow,
            }
        }
        Statement::Call(call) => walk_call(&mut call.value, &mut call.arguments, visit, &mut before),
        Statement::MethodCall(call) => walk_method(&mut call.value, &mut call.arguments, visit, &mut before),
        Statement::Return(ret) => walk_all(&mut ret.values, Spread::Values, visit, &mut before),
        Statement::If(branch) => walk(&mut branch.condition, Spread::One, visit, &mut before),
        _ => Flow::Blocked,
    };
    flow == Flow::Taken
}

/// The kind of a value, a call the same whether it gives one result
/// (`x = f()`) or all of them (`return f()`): `Spread` tells them apart.
#[derive(PartialEq)]
enum ValueKind {
    Call,
    MethodCall,
    Other(std::mem::Discriminant<RValue>),
}

fn value_kind(value: &RValue) -> ValueKind {
    match value {
        RValue::Call(_) | RValue::Select(Select::Call(_)) => ValueKind::Call,
        RValue::MethodCall(_) | RValue::Select(Select::MethodCall(_)) => ValueKind::MethodCall,
        _ => ValueKind::Other(std::mem::discriminant(value)),
    }
}

/// One bit per kind of value, equal for values of an equal [`value_kind`].
fn kind_bit(value: &RValue) -> u32 {
    1 << match value {
        RValue::Call(_) | RValue::Select(Select::Call(_)) => 0,
        RValue::MethodCall(_) | RValue::Select(Select::MethodCall(_)) => 1,
        RValue::Binary(_) => 2,
        RValue::Unary(_) => 3,
        RValue::Index(_) => 4,
        RValue::Table(_) => 5,
        RValue::Closure(_) => 6,
        RValue::Local(_) => 7,
        RValue::Literal(_) => 8,
        RValue::Global(_) => 9,
        RValue::IfExpression(_) => 10,
        _ => 11,
    }
}

/// A value giving all the results of a call or of `...` where they are
/// taken.
fn is_multiple(value: &RValue) -> bool {
    matches!(value, RValue::Call(_) | RValue::MethodCall(_) | RValue::VarArg(_))
}

/// `args` with `nil` for each parameter the body reads that they leave out
/// (a trailing `nil`, a constant inferred `nil`), where the last argument
/// may give several values: a call or `...` there would fill those
/// parameters with its other results (`show(g())` is not `show(g(), nil)`
/// when `g` returns two). A parameter the body never reads may take them.
fn fill_left_out(args: &mut Vec<RValue>, read_arity: usize) {
    if args.len() < read_arity && args.last().is_some_and(is_multiple) {
        args.resize(read_arity, RValue::Literal(Literal::Nil));
    }
}

/// How many results a statement takes from a value ([`visit_leading_values`]).
#[derive(Clone, Copy, PartialEq)]
enum Spread {
    /// One: an operand, a condition, or a value before the last of a list.
    One,
    /// All, as the last argument of a call or value of a `return`, where
    /// `(f())` keeps only the first.
    Values,
    /// As many as a store to more targets than values still needs, the last
    /// value being a call (`local a, b = f()`, also written as a fixed-result
    /// select).
    Store,
}

impl Spread {
    /// Whether `value` gives more than one result here.
    fn takes_all(self, value: &RValue) -> bool {
        match self {
            Spread::One => false,
            Spread::Values => is_multiple(value),
            Spread::Store => is_multiple(value) || matches!(value, RValue::Select(Select::Call(_) | Select::MethodCall(_) | Select::VarArg(_))),
        }
    }
}

/// A read a statement performs before one of its values is evaluated: a
/// local, literal, global or import path.
enum Earlier {
    Value(RValue),
}

/// Whether `stmts` may run other code or read a cell that it may change.
fn prefix_has_order_dependency(stmts: &[Statement], capture: &impl Fn(&RcLocal) -> bool) -> bool {
    stmts.iter().any(|statement| match statement {
        Statement::Assign(assign) => {
            assign.left.iter().any(|left| !matches!(left, LValue::Local(_)))
                || assign.right.iter().any(|value| {
                    crate::effects::summarize(value, capture).effects.has_order_dependency()
                })
        }
        Statement::Comment(_) | Statement::Empty(_) => false,
        _ => true,
    })
}

fn is_import_path(value: &RValue) -> bool {
    match value {
        RValue::Global(_) => true,
        RValue::Index(index) => matches!(*index.right, RValue::Literal(Literal::String(_))) && is_import_path(&index.left),
        _ => false,
    }
}

/// §8: a value-returning callee with a leading non-branch statement (its own
/// local, computed before the value is produced) inlines at the call site as
/// `<prefix> ; local RESULT ; <value branch>` — the RESULT-register decl is
/// INTERPOSED *after* the callee-prefix statement, not at the window start
/// (`match_value`'s assumption). This sibling matches that shape, scoped to
/// exactly one prefix statement (`t.prefix_len == 1`, set in `collect_targets`).
///
/// `stmts[i]` is the callee-prefix statement; `stmts[i+1]` is the init-less
/// `local RESULT`; `stmts[i+2..]` is the value region. We unify the canon'd
/// pattern against the UNION `prefix ++ region` (the RESULT decl spliced out): the
/// prefix statement binds as an ordinary callee-local via the existing injective
/// map, exactly as if it were at the window start. Crucially every whole-window
/// analysis (arg hoist-safety + region writes inside `try_unify_site`, the RESULT
/// read-check, callee-temp liveness) runs over the UNION, so a prefix statement
/// cannot smuggle in an unsafe reorder or hide a RESULT read.
fn match_value_prefixed(
    stmts: &[Statement],
    i: usize,
    t: &Target,
    current_func: Option<FnPtr>,
    is_func_body_top: bool,
    last_occ: &mut Liveness,
) -> Option<Hit> {
    match_value_prefixed_plain(stmts, i, t, current_func, is_func_body_top, last_occ)
        .or_else(|| match_returned_local_specialized(stmts, i, t, current_func, last_occ))
}

/// A copy whose constant arguments Luau folded through branches has another
/// length than the helper's prefix: dropped arms shorten it
/// (`collect(1, nil, 3)`), taken ones spread their statements
/// (`counted(4)`). Of a helper returning its own local, a prefix of another
/// length only a specialization matches, at one width only, and none an
/// `if` of a pruned branch's shape continues.
fn match_returned_local_specialized(
    stmts: &[Statement],
    i: usize,
    t: &Target,
    current_func: Option<FnPtr>,
    last_occ: &mut Liveness,
) -> Option<Hit> {
    if !may_specialize(t) || !matches!(t.pat.last(), Some(Statement::Return(ret)) if matches!(ret.values.as_slice(), [RValue::Local(_)])) {
        return None;
    }
    if !may_open_specialized_copy(t, &t.pat, &stmts[i], 0) {
        return None;
    }
    fn spread(stmts: &[Statement]) -> usize {
        stmts.iter().map(|statement| 1 + nested_blocks(statement).iter().map(|block| spread(&block.lock().0)).sum::<usize>()).sum()
    }
    let mut found = None;
    for k in (1..spread(&t.pat)).filter(|&k| k != t.prefix_len) {
        let Some(d) = nth_effective_index(stmts, i, k) else { break };
        if result_decl(&stmts[d]).is_some() {
            continue;
        }
        let hit = match_returned_local(stmts, i, d, t, current_func, last_occ, None, &SitePrefix::new(&stmts[i..d]), true)
            .filter(|hit| !hit.inferred.as_ref().is_some_and(|param| continues_pruned_branch(t, param, stmts, i + hit.consume)));
        if hit.is_some() {
            if found.is_some() {
                return None;
            }
            found = hit;
        }
    }
    found
}

fn match_value_prefixed_plain(
    stmts: &[Statement],
    i: usize,
    t: &Target,
    current_func: Option<FnPtr>,
    is_func_body_top: bool,
    last_occ: &mut Liveness,
) -> Option<Hit> {
    // Every window here opens with the callee prefix, an `if` of which keeps
    // its condition through canon (the prefix returns nothing).
    if head_refused(t, &stmts[i..])
        || (!may_specialize(t) && (leading_condition_refused(t, &stmts[i..]) || leading_prefix_refused(t, &stmts[i..])))
    {
        return None;
    }
    let p = t.prefix_len; // effective callee-prefix statement count (>= 1)
    // P1: the interposed init-less `local RESULT` decl is the p-th EFFECTIVE
    // statement at/after i — `i + p` (the old fixed offset) would land on an
    // `Empty` the structurer left between the prefix and the
    // decl, making `result_decl` bail and silently killing chained AtPrefix
    // reconstruction. Count only non-trivia statements instead.
    let d = nth_effective_index(stmts, i, p)?;
    let Some(r) = result_decl(&stmts[d]) else {
        // The next three forms unify the pattern against the site's prefix
        // and one plain store: a prefix that does not unify alone (from no
        // bindings, as they start) refuses them all, read once.
        let Some(site) = prefix_may_unify(t, &stmts[i..d]) else {
            return match_own_local_value(stmts, i, d, t, current_func, is_func_body_top, last_occ);
        };
        // The site local the prefix binds the returned local to, if known.
        let returned_hint = site.bindings.as_ref().and_then(|bindings| {
            let Some(Statement::Return(ret)) = t.pat.last() else { return None };
            let [RValue::Local(local)] = ret.values.as_slice() else { return None };
            Some(bindings.locals.get(local).cloned())
        });
        return match_declared_value(stmts, i, d, t, is_func_body_top, last_occ, current_func, &site)
            .or_else(|| match_embedded_value(stmts, i, d, t, current_func, is_func_body_top, last_occ, &site))
            .or_else(|| match_returned_local(stmts, i, d, t, current_func, last_occ, returned_hint.as_ref(), &site, false))
            .or_else(|| match_own_local_value(stmts, i, d, t, current_func, is_func_body_top, last_occ));
    };
    let kc = t.pat.len();
    let region_start = d + 1;
    // F2: effective-count ceiling (interposed trivia don't consume the budget).
    let max_w = raw_width_for_effective(stmts, region_start, t.pat_raw_len + 1);
    // The prefix (the callee's leading statement) is loop-invariant — neither it
    // nor its return-freeness depends on `w` — so resolve it once up front. A
    // return in the prefix means a different shape (the value branch must be the
    // last, sole returning statement), so bail before the per-width scan.
    let prefix = &stmts[i..d];
    if block_has_return(prefix) {
        return None;
    }
    let mut site: Option<Site> = None;
    let mut ambiguous = false;
    for w in kc.saturating_sub(p)..=max_w {
        if w == 0 {
            continue;
        }
        // whole-body gate (shifted bounds): refuse if the window covers the entire
        // top-level function body — the thin-wrapper / mutual-clone hazard.
        if is_func_body_top && i == 0 && region_start + w == stmts.len() {
            continue;
        }
        let region = &stmts[region_start..region_start + w];
        // Cheapest reject first: the non-allocating top-level canon length of
        // the UNION window (prefix + region, RESULT decl spliced out) rejects
        // most widths before the return scan and the deep window copy.
        if canon_top_len_of(prefix.iter().chain(region), true) != kc {
            continue;
        }
        // the value region must not contain a return: it assigns RESULT on every
        // path; a return would be a different shape.
        if block_has_return(region) {
            continue;
        }
        // The plain region, then its result-alias form ([`alias_result_leaves`]):
        // the copy computing the helper's returned locals in RESULT's register.
        let aliased = alias_result_leaves(region, &r, t.captures.uncaptured(&r))
            .filter(|rewritten| !block_has_return(rewritten) && canon_top_len_of(prefix.iter().chain(rewritten.iter()), true) == kc);
        let mut stop = false;
        for region in std::iter::once(region).chain(aliased.as_deref()) {
            let mut union: Vec<Statement> = Vec::with_capacity(p + region.len());
            union.extend_from_slice(prefix);
            union.extend_from_slice(region);
            if !charge_window(t, &union) {
                stop = true;
                break;
            }
            let cwin = {
                dprof::inc(&dprof::CANON_RECURSE_CALLS, 1);
                crate::telemetry::count("canonicalize_calls", 1);
                let _t = dprof::T::new(&dprof::CANON_RECURSE_US);
                canon_recurse(canon_top(&union, true), true)
            };
            if let Some(u) = try_unify_declared_result(t, &cwin, current_func) {
                // RESULT must be exactly the interposed decl, written-only inside the
                // union (its full computation), NOT also a callee-prefix binder (the
                // getOwnerId reassignment-collision class), and every OTHER callee temp
                // — including the consumed prefix local — must be dead after.
                if u.result.as_ref() == Some(&r)
                    && !u.callee_locals.contains(&r)
                    && !block_reads_local(prefix, &r)
                    && !block_reads_local(region, &r)
                    && !tail_has_live(last_occ, stmts, i, region_start + w, &u.callee_locals)
                {
                    record_site(&mut site, &mut ambiguous, w, &u, None);
                    break;
                }
            }
        }
        if stop {
            break;
        }
    }
    if ambiguous {
        return None;
    }
    let site = site?;
    // Absolute span from i: prefix + any interposed trivia + the RESULT decl
    // (at d) + the w-statement region. `(d - i)` counts the prefix and trivia
    // so the splice removes the interposed trivia along with the window.
    Some(Hit::call(t, (d - i) + 1 + site.width, site.unified, vec![r]))
}

/// Whether the site's prefix `prefix` (the statements before the value of
/// an `AtPrefix` target) may unify with the pattern's, and the bindings it
/// does so with: a necessary condition of [`match_declared_value`],
/// [`match_embedded_value`] and [`match_returned_local`], which unify
/// `prefix` and one plain store after it from no bindings, the prefix
/// first. No bindings known (every form tried) for a target whose
/// specializations unify instead ([`may_specialize`]), and for a narrow
/// prefix, as before; `None` refuses the three forms.
fn prefix_may_unify<'a>(t: &Target, prefix: &'a [Statement]) -> Option<SitePrefix<'a>> {
    let site = SitePrefix::new(prefix);
    if narrow_prefix(&t.pat) || may_specialize(t) || block_has_return(prefix) {
        return Some(site);
    }
    if !charge_window(t, prefix) {
        return None;
    }
    let mut bindings = Bindings::default();
    let unified = {
        let window = site.window();
        unify_block(t, &t.pat[..t.prefix_len], &window[..window.len() - 1], &mut bindings).is_ok()
    };
    unified.then(|| SitePrefix { bindings: Some(bindings), ..site })
}

/// The prefix of a plain-form site: the statements before the one plain
/// store whose window [`match_declared_value`], [`match_embedded_value`]
/// and [`match_returned_local`] unify, each with stores of its own. Canon's
/// tail rules all read returns, so a return-free prefix canonicalizes alike
/// alone and before a plain store, which is its own canon: the canonical
/// prefix is built once, on first use, with a slot after it that each store
/// takes in turn. Where the pattern's prefix unified with it alone
/// ([`prefix_may_unify`]), it holds those bindings, and a window then
/// unifies exactly when its store unifies with the pattern's last statement
/// from them.
struct SitePrefix<'a> {
    statements: &'a [Statement],
    /// The canonical prefix, then the store slot, once built.
    window: std::cell::RefCell<Option<Vec<Statement>>>,
    /// The nodes of `statements`: a window is charged to the search budget
    /// as the statements it is made of ([`charge_window`]).
    nodes: std::cell::Cell<Option<usize>>,
    bindings: Option<Bindings>,
}

impl<'a> SitePrefix<'a> {
    fn new(statements: &'a [Statement]) -> Self {
        Self { statements, window: Default::default(), nodes: Default::default(), bindings: None }
    }

    /// The canonical prefix and the store slot.
    fn window(&self) -> std::cell::RefMut<'_, Vec<Statement>> {
        std::cell::RefMut::map(self.window.borrow_mut(), |window| {
            window.get_or_insert_with(|| {
                let mut window = canon_recurse(canon_top(self.statements, true), true);
                window.push(Statement::Empty(crate::Empty {}));
                window
            })
        })
    }

    /// [`try_unify_site_any`] of the window this return-free prefix and
    /// `store` make, or from the prefix's bindings where known.
    fn unify_store(&self, t: &Target, store: Statement, current_func: Option<FnPtr>) -> Option<Unified> {
        if let Some(bindings) = &self.bindings {
            if !charge_unify(t, &[]) {
                return None;
            }
            let mut b = bindings.clone();
            unify_stmt(t, t.pat.last()?, &store, &mut b).ok()?;
            let mut window = self.window();
            *window.last_mut()? = store;
            return finish_unified(t, &window, b, current_func);
        }
        let nodes = self.nodes.get().unwrap_or_else(|| {
            let nodes = self.statements.iter().map(dbg_stmt_node_count).sum();
            self.nodes.set(Some(nodes));
            nodes
        });
        if t.search.exhausted() || !t.search.spend(nodes + dbg_stmt_node_count(&store)) {
            return None;
        }
        let mut window = self.window();
        *window.last_mut()? = store;
        try_unify_site_any(t, &window, current_func)
    }
}

/// Result-alias form of a value site (Shape A). The callee's value leaf
/// `local L = E; S(L)…; return L` is lowered at the site with the RESULT register
/// standing in for `L`: `RESULT = E; S(RESULT)…` — the result is written EARLY and
/// then read by the rest of the leaf, so it is not the `RESULT = X` terminal write
/// `match_value` expects. Rewrite each such leaf of `region` (along the tail spine
/// of `if`s whose arms write RESULT) to `local T = E; S(T)…; RESULT = T` with a
/// fresh `T`, which is observably the same (RESULT is written exactly once in the
/// leaf, never read before that write, never read from a closure, and the leaf
/// cannot leave early: no `return` — the caller checks — and no depth-zero
/// `break`/`continue`) and is exactly the shape the pattern unifies against. Leaves
/// already ending in a RESULT write are left alone. `None` when nothing changed.
fn alias_result_leaves(region: &[Statement], r: &RcLocal, allow_merged: bool) -> Option<Vec<Statement>> {
    let mut out = region.to_vec();
    let mut changed = false;
    alias_leaf_block(&mut out, r, allow_merged, &mut changed);
    changed.then_some(out)
}

fn is_plain_local_write(a: &Assign, r: &RcLocal) -> bool {
    !a.prefix
        && !a.parallel
        && !a.compound
        && a.left.len() == 1
        && a.right.len() == 1
        && matches!(&a.left[0], LValue::Local(x) if x == r)
}

fn alias_leaf_block(stmts: &mut Vec<Statement>, r: &RcLocal, allow_merged: bool, changed: &mut bool) {
    let Some(last) = stmts.iter().rposition(|s| !is_match_trivia(s)) else {
        return;
    };
    // A tail `if` whose arms write RESULT: the leaves are inside its arms. Rebuild
    // the `if` with fresh blocks (the region is a clone sharing the original's
    // block Arcs, which must not be mutated).
    if let Statement::If(f) = &stmts[last] {
        let mut then = f.then_block.lock().0.clone();
        let mut els = f.else_block.lock().0.clone();
        let mut w: FxHashSet<RcLocal> = FxHashSet::default();
        collect_written(&then, &mut w);
        collect_written(&els, &mut w);
        if w.contains(r) {
            let cond = f.condition.clone();
            alias_leaf_block(&mut then, r, allow_merged, changed);
            alias_leaf_block(&mut els, r, allow_merged, changed);
            stmts[last] = Statement::If(If::new(cond, Block(then), Block(els)));
            // SSA can reuse RESULT for a helper local before the final
            // branch, then overwrite it only on the selected path. Keep
            // that local in a fresh temporary and make each leaf's result
            // explicit before matching, including the unchanged path. The
            // arms go first: a leaf of theirs reusing RESULT too has its
            // store made terminal (`r = cache[p]; if not r or ... then ...
            // r = found; if r then ... end end`).
            if allow_merged && alias_merged_result(stmts, last, r) {
                *changed = true;
            }
            return;
        }
    }
    if matches!(&stmts[last], Statement::Assign(a) if is_plain_local_write(a, r))
        || matches!(
            &stmts[last],
            Statement::Return(_) | Statement::Break(_) | Statement::Continue(_)
        )
    {
        return;
    }
    let writes: Vec<usize> = stmts
        .iter()
        .enumerate()
        .filter(|(_, s)| matches!(s, Statement::Assign(a) if is_plain_local_write(a, r)))
        .map(|(j, _)| j)
        .collect();
    if writes.len() != 1 {
        return;
    }
    let m = writes[0];
    for (j, s) in stmts.iter().enumerate() {
        if j == m {
            continue;
        }
        let mut w: FxHashSet<RcLocal> = FxHashSet::default();
        collect_written(std::slice::from_ref(s), &mut w);
        if w.contains(r) {
            return;
        }
    }
    if block_reads_local(&stmts[..m], r)
        || has_depth_zero_loop_control(&stmts[m + 1..], 0)
        || stmts[m + 1..]
            .iter()
            .any(|s| stmt_rvalues(s).into_iter().any(|rv| rvalue_closure_reads(rv, r) > 0))
    {
        return;
    }
    let t = RcLocal::default();
    let Statement::Assign(a) = &mut stmts[m] else {
        unreachable!()
    };
    a.left[0] = LValue::Local(t.clone());
    a.prefix = true;
    for s in stmts.drain(m + 1..).collect::<Vec<_>>() {
        let s = subst_reads_owned(s, r, &t);
        stmts.push(s);
    }
    stmts.push(Statement::Assign(Assign {
        node_origin: Default::default(),
        left: vec![LValue::Local(r.clone())],
        right: vec![RValue::Local(t)],
        prefix: false,
        parallel: false,
        compound: false,
    }));
    *changed = true;
}

/// Matching-only normalization of `R = E; S(R); if c then R = V end`
/// into `local T = E; S(T); if c then R = V else R = T end`.
///
/// The caller requires R to be uncaptured in the whole chunk. Its first
/// value must be defined before any read, every later store must be a
/// terminal leaf, and no path may leave the region before that leaf. We
/// neither move evaluations nor duplicate them: only a private register
/// and its reads change names. Exact unification still proves the helper
/// and every argument, and the usual liveness/arity/frame gates still run.
fn alias_merged_result(stmts: &mut [Statement], last: usize, r: &RcLocal) -> bool {
    let Some(first) = stmts[..last].iter().position(|statement| {
        matches!(statement, Statement::Assign(assign) if is_plain_local_write(assign, r))
    }) else {
        return false;
    };
    if block_reads_local(&stmts[..=first], r)
        || block_writes_local(&stmts[..first], r)
        || !result_writes_are_terminal(&stmts[first + 1..=last], r)
        || has_depth_zero_loop_control(&stmts[first + 1..=last], 0)
        || closures_capture_any(&stmts[first..=last], std::slice::from_ref(r))
    {
        return false;
    }

    let temp = RcLocal::default();
    let Statement::Assign(assign) = &mut stmts[first] else { unreachable!() };
    assign.left[0] = LValue::Local(temp.clone());
    assign.prefix = true;
    for statement in &mut stmts[first + 1..=last] {
        *statement = subst_reads_owned(statement.clone(), r, &temp);
    }
    let Statement::If(branch) = &mut stmts[last] else { unreachable!() };
    complete_result_leaves(&mut branch.then_block.lock().0, r, &temp);
    complete_result_leaves(&mut branch.else_block.lock().0, r, &temp);
    true
}

/// The preceding proof permits only tail stores and fallthrough here.
/// Preserve explicit stores; a fallthrough path keeps the original value.
fn complete_result_leaves(stmts: &mut Vec<Statement>, result: &RcLocal, original: &RcLocal) {
    match stmts.iter_mut().rfind(|statement| !is_match_trivia(statement)) {
        Some(Statement::Assign(assign)) if is_plain_local_write(assign, result) => return,
        Some(Statement::If(branch)) => {
            complete_result_leaves(&mut branch.then_block.lock().0, result, original);
            complete_result_leaves(&mut branch.else_block.lock().0, result, original);
            return;
        }
        _ => {}
    }
    stmts.push(Assign::new(vec![result.clone().into()], vec![original.clone().into()]).into());
}

/// `s` with every (non-closure) read of `old` replaced by `new`, nested blocks
/// included. Block-bearing statements are REBUILT with fresh blocks so a shared
/// original block Arc is never mutated (mirrors `canon_children_owned`).
fn subst_reads_owned(s: Statement, old: &RcLocal, new: &RcLocal) -> Statement {
    let sub_block = |b: &Arc<Mutex<Block>>| -> Block {
        Block(
            b.lock()
                .0
                .iter()
                .cloned()
                .map(|st| subst_reads_owned(st, old, new))
                .collect(),
        )
    };
    match s {
        Statement::If(mut f) => {
            f.condition.replace_values_read(old, new);
            let then = sub_block(&f.then_block);
            let els = sub_block(&f.else_block);
            Statement::If(If::new(f.condition, then, els))
        }
        Statement::While(mut w) => {
            w.condition.replace_values_read(old, new);
            let block = sub_block(&w.block);
            Statement::While(While::new(w.condition, block))
        }
        Statement::Repeat(mut rp) => {
            rp.condition.replace_values_read(old, new);
            let block = sub_block(&rp.block);
            Statement::Repeat(Repeat::new(rp.condition, block))
        }
        Statement::NumericFor(mut nf) => {
            nf.initial.replace_values_read(old, new);
            nf.limit.replace_values_read(old, new);
            nf.step.replace_values_read(old, new);
            let block = sub_block(&nf.block);
            Statement::NumericFor(Box::new(NumericFor {
                block: Arc::new(Mutex::new(block)),
                initial: nf.initial,
                limit: nf.limit,
                step: nf.step,
                counter: nf.counter,
            }))
        }
        Statement::GenericFor(mut gf) => {
            for rv in &mut gf.right {
                rv.replace_values_read(old, new);
            }
            let block = sub_block(&gf.block);
            Statement::GenericFor(GenericFor {
                res_locals: gf.res_locals,
                right: gf.right,
                block: Arc::new(Mutex::new(block)),
                origin: gf.origin,
            })
        }
        mut other => {
            other.replace_values_read(old, new);
            other
        }
    }
}

#[derive(Clone)]
struct Unified {
    args: Vec<RValue>,
    result: Option<RcLocal>,
    /// The caller-side locals the callee's own (non-result) locals mapped onto —
    /// the region's internal temps. They cease to exist once the region becomes a
    /// call, so the site is only valid if none is live afterwards.
    callee_locals: FxHashSet<RcLocal>,
    /// The caller locals the helper's returned locals (`Target::returns`)
    /// mapped onto, in return order: the call's results.
    returned: Vec<RcLocal>,
    /// The parameter a constant argument was inferred for
    /// ([`try_inferred_constant`]).
    inferred: Option<RcLocal>,
    /// The indices of the written parameters, whose arguments are, for now,
    /// the caller locals standing for them ([`absorb_arguments`]).
    written: Vec<usize>,
    /// The first parameter whose argument may run code and is evaluated
    /// where the body reads it ([`Target::leading`]): every argument the site
    /// evaluated before the body must come before it.
    first_moved: Option<usize>,
}

fn try_unify_site(t: &Target, cwin: &[Statement], current_func: Option<FnPtr>) -> Option<Unified> {
    try_unify_seeded(t, cwin, current_func, Bindings::default())
}

/// [`try_unify_site`] from bindings fixed in advance (the result local, an
/// elided identity parameter: [`match_assigned_value`]).
fn try_unify_seeded(t: &Target, cwin: &[Statement], current_func: Option<FnPtr>, mut b: Bindings) -> Option<Unified> {
    dprof::inc(&dprof::UNIFY_CALLS, 1);
    crate::telemetry::count("unify_calls", 1);
    let _t = dprof::T::new(&dprof::UNIFY_US);
    if unify_block(t, &t.pat, cwin, &mut b).is_err() {
        return None;
    }
    finish_unified(t, cwin, b, current_func)
}

/// Refuse a site whose region unified with a helper, counting why
/// (`--stats-json`).
fn refused<T>(reason: &'static str) -> Option<T> {
    crate::reconstruction_stats::refuse_site(reason);
    None
}

fn finish_unified(t: &Target, cwin: &[Statement], b: Bindings, current_func: Option<FnPtr>) -> Option<Unified> {
    finish_unified_reading(t, cwin, b, current_func, t.leading())
}

/// `leading`: the leading reads of the pattern `cwin` unified with, a
/// specialization's own where the constants folded code away.
fn finish_unified_reading(
    t: &Target,
    cwin: &[Statement],
    mut b: Bindings,
    // The function the site is in: its registers read alike across calls.
    current_func: Option<FnPtr>,
    leading: &crate::evaluation_order::LeadingReads,
) -> Option<Unified> {
    // A fold variant's equations, proven: the parameters they solve are
    // the call's constant arguments.
    // A copied upvalue keeps its creation-time value: the helper's and the
    // site's copies must be taken with no write between them.
    if !t.captures.copies_agree_at(t.func_ptr as usize, current_func.map(|function| function as usize)) {
        return refused("copy_capture_changed");
    }
    if let Err(reason) = resolve_equations(t, &mut b, current_func) {
        return reason.and_then(refused);
    }
    // A false truth a select kept the arm of is the argument a reader
    // expects, as for an inferred one ([`falsy_argument`]).
    for param in &b.truths {
        if b.params.get(param).is_some_and(|value| matches!(value, RValue::Literal(Literal::Nil | Literal::Boolean(false)))) {
            b.params.insert(param.clone(), RValue::Literal(falsy_argument(t, param)));
        }
    }
    // A specialization variant passes its constant, where nothing the
    // specialization kept (a function literal's capture) read the argument
    // the site passed instead.
    if let Some((param, truth)) = &t.inferred {
        if b.params.contains_key(param) {
            return refused("constant_parameter_still_read");
        }
        b.params.insert(param.clone(), RValue::Literal(truth.literal()));
    }
    let mut args = Vec::with_capacity(t.param_order.len());
    let mut written = Vec::new();
    for (idx, p) in t.param_order.iter().enumerate() {
        if t.written_params.contains(p) {
            // Written param: matched as a callee local, the site's own `L`.
            // Its argument is `L` until `absorb_arguments` finds the copy
            // `local L = ARG` that initialised it, or proves `L` a caller
            // local the parameter could stand for. Never `nil`-supplied.
            let Some(local) = b.locals.get(p) else {
                return refused("written_parameter_unbound");
            };
            written.push(idx);
            args.push(RValue::Local(local.clone()));
            continue;
        }
        match b.params.get(p) {
            Some(e) => args.push(e.clone()),
            // A parameter never bound during unification. If the body NEVER reads it
            // (F6a), the region legitimately matched the body minus that param: on a
            // non-variadic helper (`is_variadic` is refused in `collect_targets`) an
            // unread param is unobservable, so supply `nil` — exactly what Luau passes
            // for a missing/dropped argument. A read param that failed to bind is a
            // genuine mismatch and still refuses the whole site. (A write-only param
            // never reaches here: it fails `unify_local`'s identity branch first.)
            None if t.unread.contains(p) => args.push(RValue::Literal(Literal::Nil)),
            None => return refused("parameter_unbound"),
        }
    }
    // Trim trailing `nil`s we supplied for unread params: `f(a, nil)` ≡ `f(a)` for a
    // non-variadic helper, and the shorter form reads better. Only OUR inserted nils
    // are trimmed (the position's param is in `unread`); a real trailing `nil` the
    // caller passed to a READ param is kept (its param is not in `unread`).
    // A variant's flag left out ([`InferredTruth::Omitted`]).
    while args
        .last()
        .is_some_and(|a| matches!(a, RValue::Literal(Literal::Nil)))
        && (t.unread.contains(&t.param_order[args.len() - 1])
            || b.truths.contains(&t.param_order[args.len() - 1])
            || matches!(&t.inferred, Some((param, InferredTruth::Omitted)) if *param == t.param_order[args.len() - 1]))
    {
        args.pop();
    }
    // Argument hoist-safety. Turning the region back into `f(args)` evaluates
    // every argument at the call site (before the body), in parameter order.
    // That is sound only when each argument can be moved to the front without
    // changing observable behaviour:
    //   * total and effect-free — Luau operators can invoke metamethods or throw,
    //     even though the generic `SideEffects` trait only propagates operand
    //     effects, so admit only atomic Local/Literal snapshots;
    //   * value stability — it must read no local the region writes, so its value
    //     can't change between the front and its in-body use point.
    // A genuine inlined arg with side effects survives in the copy as a `local`
    // temp (the per-function inliner won't hoist it past an effect), which binds
    // here as a side-effect-free `Local` and is accepted. Everything else: REFUSE.
    //
    // Callback/metamethod writes are not syntactic region writes. A module
    // census protects reference-captured cells independently of upstream SSA
    // cleanup, so the proof holds even when matching a handwritten shape.
    if t.free_cells().iter().any(|local| {
        t.captures.register_of(local, current_func.map(|function| function as usize))
            && crate::evaluation_order::region_late_read_conflict(cwin, local, &t.captures.may_change(local))
    }) {
        return refused("late_read_conflict");
    }
    let mut region_writes: FxHashSet<RcLocal> = FxHashSet::default();
    collect_written(cwin, &mut region_writes);
    // An assigned result is written only by the leaves, the last effect on
    // their paths, so every read of it in the region, an argument's
    // included, sees the value it had at the call; unless a closure writes
    // it meanwhile (the terminal-write exception).
    if b.assigned && let Some(result) = &b.result {
        if !result_writes_are_terminal(cwin, result) {
            return refused("result_written_before_its_leaf");
        }
        let read = block_reads_local(cwin, result) || args.iter().any(|a| reads_local(a, result));
        if read && t.captures.closure_written(result) {
            return refused("result_written_by_closure");
        }
        // A closure of the region holding the result's cell would see the
        // leaf's store, where the helper's closure holds its own parameter.
        if args.iter().any(|a| reads_local(a, result)) && closures_capture_any(cwin, std::slice::from_ref(result)) {
            return refused("result_captured_in_region");
        }
        region_writes.remove(result);
    }
    // Other arguments may run code when the body reads their parameters
    // first, in parameter order (`Target::leading`): they ran right before
    // the inlined body, after every argument the site evaluated before it
    // (`absorb_arguments`).
    let mut unstable: Vec<(&RcLocal, bool)> = Vec::new();
    let mut first_moved = None;
    for (idx, a) in args.iter().enumerate() {
        // A written parameter's local is the region's to write.
        if written.contains(&idx) {
            continue;
        }
        let stable = |value: &RValue| t.captures.stable_at(value, current_func.map(|function| function as usize));
        if !stable(a) && !stable_table(a, &stable) {
            unstable.push((&t.param_order[idx], matches!(a, RValue::Local(_))));
            first_moved.get_or_insert(idx);
        }
        if reads_on_evaluation(a).iter().any(|read| region_writes.contains(*read)) {
            return refused("argument_reads_region_write");
        }
    }
    if !leading.admits(unstable) {
        return refused("unstable_argument");
    }
    // Each returned local is declared by the pattern, so the site's matching
    // declaration bound it. The caller's local outlives the region.
    let Some(returned) = t.returns.iter().map(|l| b.locals.get(l).cloned()).collect::<Option<Vec<_>>>() else {
        return refused("returned_local_unbound");
    };
    // A discard target's call hands back the written parameter every leaf
    // returns: the copy's local for it, which the call declares
    // ([`absorb_arguments`]).
    let handed_back = t.returns_parameter.as_ref().filter(|param| t.written_params.contains(param)).and_then(|param| b.locals.get(param).cloned());
    let mut callee_locals: FxHashSet<RcLocal> = b.locals.into_values().collect();
    for l in returned.iter().chain(&handed_back) {
        callee_locals.remove(l);
    }
    // A select's twin stands for copies whose `and` arms got truthy values.
    if !t.select_truthy.iter().all(|param| {
        t.param_order.iter().position(|p| p == param).and_then(|at| args.get(at)).is_some_and(crate::select_value::known_truthy)
    }) {
        return refused("select_arm_not_truthy");
    }
    let mut inferred = None;
    if let Some((param, _)) = &t.inferred {
        // A `nil` stays written: Luau's inliner weighs a constant argument,
        // not one left out, and the copy has another shape only for one.
        if !specialization_is_honest(t, cwin, &args) {
            return refused("specialization_no_larger_than_call");
        }
        inferred = Some(param.clone());
    }
    Some(Unified {
        // Every target is non-variadic, so a trailing call's extra results
        // fill no parameter the body reads: `helper(f())` needs no `(f())`,
        // whether the site or a written parameter's copy adjusted it.
        args: args.into_iter().map(crate::untruncated).collect(),
        result: b.result,
        callee_locals,
        returned,
        inferred,
        written,
        first_moved,
    })
}

/// Proves a fold variant's equations ([`Bindings::equations`], plan E2):
/// each parameter they read is bound to a constant by the match or solved
/// from them ([`fold::solve_equations`]), and every equation folds to its
/// literal bit for bit. The solved parameters join the bindings as the
/// call's constant arguments. Refused (with the reason) where the match
/// recorded no equation (the target itself stands for it), an equation is
/// a value the helper returns whole (a copy folded whole is the constant
/// ledger's), a parameter an equation reads is bound to anything but a
/// constant, or no proof holds.
fn resolve_equations(t: &Target, b: &mut Bindings, current_func: Option<FnPtr>) -> Result<(), Option<&'static str>> {
    let Some(helpers) = t.fold.as_deref() else { return Ok(()) };
    let equations = std::mem::take(&mut b.equations);
    if equations.is_empty() {
        return if b.truth_folded { Ok(()) } else { Err(None) };
    }
    if equations.iter().any(|(pattern, _)| t.fold_roots.iter().any(|root| rvalue_exact_eq(root, pattern))) {
        return Err(Some("fold_whole_value"));
    }
    // Each constant an equation stands for is one the helper's copies in
    // this function refer to: a literal written by hand with another value
    // (`{ time = 0.5 }` beside `linear(6)` copies) stays as it is.
    let caller = t.lines.as_ref().and_then(|lines| lines.caller(current_func));
    let inside = |pattern: &RValue, literal: &Literal| match (literal, &t.lines, caller, t.proto) {
        (Literal::Number(number), Some(lines), Some(caller), Some(helper)) => {
            lines.copies.constant_in_copies(Some(caller), helper, number.to_bits())
        }
        // Text holding the helper's own text it concatenates.
        (Literal::String(site), ..) => text_concat(pattern) && {
            let RValue::Binary(binary) = pattern else { unreachable!() };
            [&binary.left, &binary.right].iter().any(|side| {
                matches!(side.as_ref(), RValue::Literal(Literal::String(text)) if !text.is_empty() && site.windows(text.len()).any(|window| window == text.as_slice()))
            })
        },
        _ => false,
    };
    if !equations.iter().all(|(pattern, literal)| inside(pattern, literal)) {
        return Err(Some("fold_constant_outside_copies"));
    }
    let mut known = FxHashMap::default();
    let mut unknowns = Vec::new();
    for param in &t.param_order {
        if !t.params.contains(param) || !equations.iter().any(|(pattern, _)| fold::reads(pattern, param) > 0) {
            continue;
        }
        match b.params.get(param) {
            Some(RValue::Literal(literal)) => {
                known.insert(param.clone(), fold::Value::of(literal).ok_or(Some("fold_argument_not_constant"))?);
            }
            Some(_) => return Err(Some("fold_argument_not_constant")),
            None => unknowns.push(param.clone()),
        }
    }
    let solved = fold::solve_equations(&equations, &known, &unknowns, helpers).ok_or(Some("fold_unsolved"))?;
    for (param, value) in solved {
        if matches!(value, fold::Value::Number(number) if !number.is_finite()) {
            return Err(Some("fold_unsolved"));
        }
        b.params.insert(param, RValue::Literal(value.literal()));
    }
    Ok(())
}

/// Whether every write of the result `r` in the canonical region `stmts` is
/// a leaf store `r = X`: the region's last statement, or the last of an arm
/// of the `if` ending it, recursively. Nothing runs after such a store on
/// its path, and nothing else may write `r` (a closure of the region
/// included).
fn result_writes_are_terminal(stmts: &[Statement], r: &RcLocal) -> bool {
    let last = stmts.iter().rposition(|s| !is_match_trivia(s));
    stmts.iter().enumerate().all(|(k, statement)| {
        let mut closure_writes = FxHashSet::default();
        match statement {
            Statement::Assign(assign) if Some(k) == last && is_plain_local_write(assign, r) => {
                collect_written_in_closures(&assign.right[0], &mut closure_writes);
                !closure_writes.contains(r)
            }
            Statement::If(branch) if Some(k) == last => {
                collect_written_in_closures(&branch.condition, &mut closure_writes);
                !closure_writes.contains(r)
                    && result_writes_are_terminal(&branch.then_block.lock().0, r)
                    && result_writes_are_terminal(&branch.else_block.lock().0, r)
            }
            other => !block_writes_local(std::slice::from_ref(other), r),
        }
    })
}

/// Exact Tier-A match first; when a parameter controls a branch, fall back to a
/// verified partial evaluation.  The fallback never trusts the partial match:
/// it only uses it to seed arguments, specializes a deep copy of the recovered
/// definition, then requires a full structural unification against the site.
fn try_unify_site_any(t: &Target, cwin: &[Statement], current_func: Option<FnPtr>) -> Option<Unified> {
    if !charge_unify(t, cwin) {
        return None;
    }
    try_unify_site(t, cwin, current_func).or_else(|| try_unify_specialized_site(t, cwin, current_func))
}

/// [`try_unify_site_any`] of a region storing into a result its site
/// declared without a value: a `return nil` leaf of the pattern may stand
/// for an empty block there ([`Bindings::elide_nil`]).
fn try_unify_declared_result(t: &Target, cwin: &[Statement], current_func: Option<FnPtr>) -> Option<Unified> {
    if !charge_unify(t, cwin) {
        return None;
    }
    try_unify_seeded(t, cwin, current_func, Bindings { elide_nil: true, ..Bindings::default() })
        .or_else(|| try_unify_specialized_site(t, cwin, current_func))
}

/// Fuel for unifying one candidate window: the pattern's node count, the most
/// a lockstep unification walks. Building the window is charged once, where
/// it is built (`canon_window`), however many targets then compare against it.
fn charge_unify(t: &Target, _cwin: &[Statement]) -> bool {
    t.search.spend(t.pat_nodes)
}

/// Whether `window` can canonicalize to statements of `t.pat`'s kinds, checked
/// before building the canonical copy. Canon keeps each top-level kind except
/// that an `if` may fuse into an assignment or a return (N4/N5), and a value
/// pattern's `return` stands for the site's RESULT assignment. A specializable
/// target changes shape under partial evaluation and a written-param target
/// matches after a consumed prefix, so both skip the gate.
fn plain_kinds_may_match(t: &Target, window: &[Statement]) -> bool {
    if t.specializable || !t.written_params.is_empty() {
        return true;
    }
    let mut real = window.iter().filter(|s| !is_match_trivia(s));
    t.pat.iter().all(|pattern| {
        real.next().is_some_and(|site| {
            std::mem::discriminant(site) == std::mem::discriminant(pattern)
                || matches!(
                    (pattern, site),
                    (Statement::Assign(_) | Statement::Return(_), Statement::If(_))
                        | (Statement::Return(_), Statement::Assign(_))
                )
        })
    })
}

/// Fuel for building a canonical window: its node count. Once the fuel is
/// gone, refuses without counting.
fn charge_window(t: &Target, window: &[Statement]) -> bool {
    !t.search.exhausted() && t.search.spend(window.iter().map(dbg_stmt_node_count).sum())
}

fn try_unify_cps_site(
    t: &Target,
    window: &[Statement],
    cwin: &[Statement],
    continuation: &[Statement],
    current_func: Option<FnPtr>,
) -> Option<Unified> {
    if !t.cps_loop_return
        || continuation.is_empty()
        || !sequence_has_return_tail(continuation)
        || has_depth_zero_loop_control(continuation, 0)
        || !charge_unify(t, cwin)
    {
        return None;
    }
    let continuation = canon(continuation);
    if tail_copy_falls_through(window, &continuation) {
        return None;
    }
    let mut bindings = Bindings::default();
    if !cps_unify_block(t, &t.pat, cwin, &continuation, true, &mut bindings) {
        return None;
    }
    finish_unified(t, cwin, bindings, current_func)
}

fn cps_unify_block(
    t: &Target,
    pattern: &[Statement],
    candidate: &[Statement],
    continuation: &[Statement],
    allow_fallthrough_continuation: bool,
    bindings: &mut Bindings,
) -> bool {
    if candidate.len() < pattern.len() {
        return false;
    }

    // The inliner copies the caller continuation not only at an early-return
    // edge, but also after the callee's ordinary fallthrough.  Consequently a
    // structured branch can be `CALLEE_PREFIX; CONTINUATION` while the recovered
    // helper branch is just `CALLEE_PREFIX`.  Match the helper prefix first, then
    // accept only an empty suffix (fall through to the continuation outside the
    // current structured block) or a fully verified cloned continuation.
    let mut trial = bindings.clone();
    for (index, (left, right)) in pattern.iter().zip(&candidate[..pattern.len()]).enumerate() {
        let statement_reaches_callee_end =
            allow_fallthrough_continuation && index + 1 == pattern.len();
        if !cps_unify_stmt(
            t,
            left,
            right,
            continuation,
            statement_reaches_callee_end,
            &mut trial,
        ) {
            return false;
        }
    }

    let suffix = &candidate[pattern.len()..];
    if !suffix.is_empty() {
        if !allow_fallthrough_continuation {
            return false;
        }
        let suffix = canon(suffix);
        if !crate::factor_common_tails::block_alpha_eq(continuation, &suffix) {
            return false;
        }
    }
    *bindings = trial;
    true
}

fn cps_unify_stmt(
    t: &Target,
    pattern: &Statement,
    candidate: &Statement,
    continuation: &[Statement],
    reaches_callee_end: bool,
    bindings: &mut Bindings,
) -> bool {
    let ctx = t.ctx();
    match (pattern, candidate) {
        (Statement::If(left), Statement::If(right)) => {
            unify_rvalue(&ctx, &left.condition, &right.condition, bindings).is_ok()
                && cps_unify_block(
                    t,
                    &left.then_block.lock().0,
                    &right.then_block.lock().0,
                    continuation,
                    reaches_callee_end,
                    bindings,
                )
                && cps_unify_block(
                    t,
                    &left.else_block.lock().0,
                    &right.else_block.lock().0,
                    continuation,
                    reaches_callee_end,
                    bindings,
                )
        }
        (Statement::GenericFor(left), Statement::GenericFor(right)) => {
            left.res_locals.len() == right.res_locals.len()
                && left.right.len() == right.right.len()
                && left
                    .res_locals
                    .iter()
                    .zip(&right.res_locals)
                    .all(|(pl, cl)| unify_local(&ctx, pl, cl, bindings).is_ok())
                && left
                    .right
                    .iter()
                    .zip(&right.right)
                    .all(|(pl, cl)| unify_rvalue(&ctx, pl, cl, bindings).is_ok())
                && cps_unify_loop_body(
                    t,
                    &left.block.lock().0,
                    &right.block.lock().0,
                    continuation,
                    bindings,
                )
        }
        (Statement::NumericFor(left), Statement::NumericFor(right)) => {
            unify_rvalue(&ctx, &left.initial, &right.initial, bindings).is_ok()
                && unify_rvalue(&ctx, &left.limit, &right.limit, bindings).is_ok()
                && unify_rvalue(&ctx, &left.step, &right.step, bindings).is_ok()
                && unify_local(&ctx, &left.counter, &right.counter, bindings).is_ok()
                && cps_unify_loop_body(
                    t,
                    &left.block.lock().0,
                    &right.block.lock().0,
                    continuation,
                    bindings,
                )
        }
        (Statement::While(left), Statement::While(right)) => {
            unify_rvalue(&ctx, &left.condition, &right.condition, bindings).is_ok()
                && cps_unify_loop_body(
                    t,
                    &left.block.lock().0,
                    &right.block.lock().0,
                    continuation,
                    bindings,
                )
        }
        (Statement::Repeat(left), Statement::Repeat(right)) => {
            unify_rvalue(&ctx, &left.condition, &right.condition, bindings).is_ok()
                && cps_unify_loop_body(
                    t,
                    &left.block.lock().0,
                    &right.block.lock().0,
                    continuation,
                    bindings,
                )
        }
        (Statement::Return(_), _) => false,
        _ => unify_stmt(t, pattern, candidate, bindings).is_ok(),
    }
}

fn cps_unify_loop_body(
    t: &Target,
    pattern: &[Statement],
    candidate: &[Statement],
    continuation: &[Statement],
    bindings: &mut Bindings,
) -> bool {
    // An exact `return` here would exit the caller and skip K; after refolding it
    // exits only the helper and the caller executes K. Every loop-return edge must
    // therefore go through the continuation-proving rule below.
    if !block_has_return(pattern) {
        let mut exact = bindings.clone();
        if cps_unify_block(t, pattern, candidate, continuation, false, &mut exact) {
            *bindings = exact;
            return true;
        }
    }
    cps_unify_loop_exit(t, pattern, candidate, continuation, bindings)
}

/// Match the canonical lowering of `if C then return end` inside an inlined
/// loop.  The caller cannot jump out of the helper directly, so the structurer
/// emits `if not C then continue end; CONTINUATION`.  We accept it only when the
/// copied suffix is alpha-equivalent to the actual parent continuation.
fn cps_unify_loop_exit(
    t: &Target,
    pattern: &[Statement],
    candidate: &[Statement],
    continuation: &[Statement],
    bindings: &mut Bindings,
) -> bool {
    let [Statement::If(pattern_guard)] = pattern else {
        return false;
    };
    let Some((Statement::If(candidate_guard), copied_continuation)) = candidate.split_first()
    else {
        return false;
    };
    let pattern_then = pattern_guard.then_block.lock();
    let pattern_else = pattern_guard.else_block.lock();
    let candidate_then = candidate_guard.then_block.lock();
    let candidate_else = candidate_guard.else_block.lock();
    if !pattern_else.0.is_empty()
        || !matches!(pattern_then.0.as_slice(), [Statement::Return(ret)] if ret.values.is_empty())
        || !candidate_else.0.is_empty()
    {
        return false;
    }

    let ctx = t.ctx();
    // Before `recover_guard_continue`, the structurer represents the callee's
    // loop return directly as `if C then CONTINUATION end`.  This is the shape
    // present when de-inline runs, and the copied branch must equal K in full.
    // A copy inside the loop must leave the caller as the continuation does,
    // checked before `canon` drops its final `return`: without one it would
    // keep looping (`if C then K end` is not `if C then K; return end`).
    if copied_continuation.is_empty() && sequence_has_return_tail(&candidate_then.0) {
        let candidate_then = canon(&candidate_then.0);
        let continuation_equal =
            crate::factor_common_tails::block_alpha_eq(continuation, &candidate_then);
        if continuation_equal {
            let mut trial = bindings.clone();
            if unify_rvalue(
                &ctx,
                &pattern_guard.condition,
                &candidate_guard.condition,
                &mut trial,
            )
            .is_ok()
            {
                *bindings = trial;
                return true;
            }
        }
    }

    // Also recognize the normalized form produced later by
    // `recover_guard_continue`: `if not C then continue end; CONTINUATION`.
    if !matches!(candidate_then.0.as_slice(), [Statement::Continue(_)]) {
        return false;
    }
    let mut trial = bindings.clone();
    if unify_rvalue(
        &ctx,
        &pattern_guard.condition,
        &negate_canon(candidate_guard.condition.clone()),
        &mut trial,
    )
    .is_err()
    {
        return false;
    }
    if !sequence_has_return_tail(copied_continuation) {
        return false;
    }
    let copied = canon(copied_continuation);
    let equal = crate::factor_common_tails::block_alpha_eq(&continuation, &copied);
    if equal {
        *bindings = trial;
    }
    equal
}

/// Whether no window opening with `stmts` can match `t`, read off its first
/// statement alone, before any window is built. Canon keeps a leading
/// assignment or call as it stands, and so do the rewrites of a window's
/// returns and `continue`s, so the exact unification of every window here
/// starts by unifying that statement with the pattern's first, from no
/// bindings (`try_unify_site`). Where that fails, only a specialized body
/// (`may_specialize`) or a continuation proof (`cps_loop_return`) could
/// still match.
fn head_refused(t: &Target, stmts: &[Statement]) -> bool {
    !t.cps_loop_return && !may_specialize(t) && leading_statement_refused(t, stmts)
}

/// Whether the first statement of `stmts`, an assignment or a call, which
/// heads every window opening there, fails to unify with the pattern's
/// first statement from no bindings, and so from any bindings
/// (`head_refused`).
fn leading_statement_refused(t: &Target, stmts: &[Statement]) -> bool {
    match stmts.iter().find(|statement| !is_match_trivia(statement)) {
        Some(head @ (Statement::Assign(_) | Statement::Call(_) | Statement::MethodCall(_))) => {
            unify_stmt(t, &t.pat[0], head, &mut Bindings::default()).is_err()
        }
        _ => false,
    }
}

/// Whether the plain statements opening `stmts` (assignments with values,
/// calls) fail to unify, one for one and from no bindings, with the
/// statements opening `t`'s prefix. Canon keeps such statements as they are
/// and in place (it only drops trivia), so every window of a prefixed
/// matcher, which unifies its prefix first and from no stricter bindings
/// than these, is refused with them. Stops at the first other statement.
fn leading_prefix_refused(t: &Target, stmts: &[Statement]) -> bool {
    let mut b = Bindings::default();
    let site = stmts.iter().filter(|statement| !is_match_trivia(statement));
    for (pattern, statement) in t.pat[..t.prefix_len].iter().zip(site) {
        let plain = match statement {
            Statement::Assign(assign) => !assign.right.is_empty(),
            Statement::Call(_) | Statement::MethodCall(_) => true,
            _ => false,
        };
        if !plain {
            return false;
        }
        if unify_stmt(t, pattern, statement, &mut b).is_err() {
            return true;
        }
    }
    false
}

/// Whether [`try_unify_specialized_site`] can match anything: a window
/// shorter than the pattern is worth building only then.
fn may_specialize(t: &Target) -> bool {
    (t.specializable && !t.params.is_empty()) || (1..=MAX_TRUTH_PARAMS).contains(&t.truth_params.len())
}

fn try_unify_specialized_site(t: &Target, cwin: &[Statement], current_func: Option<FnPtr>) -> Option<Unified> {
    let unified = try_seeded_specialization(t, cwin, current_func, &Bindings::default())
        .or_else(|| try_inferred_constant(t, cwin, current_func))?;
    // Honesty, part (b): no specialized copy where line info shows none
    // of the helper's code.
    if t.lines.as_ref().is_some_and(|lines| lines.absent(current_func, t.proto)) {
        return refused("specialization_outside_copies");
    }
    Some(unified)
}

/// Exactly one leading scalar declaration consumed as a direct argument of the
/// adjacent call. No nested expression, statement, or closure search is needed.
fn leading_scalar_snapshot(stmts: &[Statement]) -> Option<(&RcLocal, &RValue, usize)> {
    let [Statement::Assign(assign), Statement::Call(call), ..] = stmts else { return None };
    let ([LValue::Local(local)], [value]) = (assign.left.as_slice(), assign.right.as_slice()) else { return None };
    let named = local.0.0.lock().0.is_some();
    if !assign.prefix || assign.parallel || assign.compound || local.preserve_binding()
        || (named && !crate::inline_temps::is_generated_temp(local))
    { return None; }
    let argument = call.arguments.iter().position(|value| matches!(value, RValue::Local(read) if read == local))?;
    Some((local, value, argument))
}

fn concat_literal(value: &RValue) -> bool {
    matches!(value, RValue::Literal(Literal::String(_) | Literal::Number(_)))
        // Pi/non-finite numeric spellings can read the environment.
        && crate::effects::intrinsic(value, &|_| false).is_total_pure()
}

fn specializable_leading_concat(stmts: &[Statement], params: &FxHashSet<RcLocal>,
    captures: &crate::deinline_safety::CaptureSafety) -> bool {
    if !captures.unique_function_bodies() || captures.dynamic_environment() { return false; }
    let Some((local, RValue::Binary(binary), _)) = leading_scalar_snapshot(stmts) else { return false };
    let parameter = |value: &RValue| matches!(value, RValue::Local(read) if params.contains(read));
    binary.operation == BinaryOperation::Concat
        && [&*binary.left, &*binary.right].into_iter().all(|value| concat_literal(value) || parameter(value))
        && (parameter(&binary.left) || parameter(&binary.right))
        && !params.contains(local) && captures.uncaptured(local) && captures.never_reassigned(local)
        && count_local_reads(stmts, local) == 1
}

/// Used speculatively only to expose parameter positions to the seed unifier.
/// The emitted match must separately prove this motion after substitution.
fn expand_leading_scalar_snapshot(stmts: &mut Vec<Statement>) -> bool {
    let Some((_, value, argument)) = leading_scalar_snapshot(stmts) else { return false };
    let value = value.clone();
    let Statement::Call(call) = &mut stmts[1] else { unreachable!() };
    call.arguments[argument] = value;
    stmts.remove(0);
    true
}

fn fold_specialized_leading_concat(t: &Target, specialized: &mut Vec<Statement>) -> bool {
    if t.kind != TKind::Void || t.orphan.is_some()
        || !specializable_leading_concat(&t.pat, &t.params, &t.captures)
    { return false; }
    let Some((local, value, _)) = leading_scalar_snapshot(specialized) else { return false };
    if leading_scalar_snapshot(&t.pat).is_none_or(|(original, _, _)| original != local) { return false; }
    // Luau concatenates primitive strings/numbers without invoking a
    // metamethod. Keep every leaf's ordinary emission proof; unknown values,
    // booleans, nil, calls and environment-backed literals remain effectful.
    let nodes = match value {
        RValue::Literal(Literal::String(_)) => 1,
        RValue::Binary(binary) if binary.operation == BinaryOperation::Concat
            && concat_literal(&binary.left) && concat_literal(&binary.right) => 3,
        _ => return false,
    };
    let summary = crate::effects::Summary { effects: crate::effects::Effects::ALLOCATION, nodes, exhausted: false };
    if !crate::evaluation_order::can_sink_with_summary(&specialized[1], local, value,
        &|read| !t.captures.uncaptured(read), &|_| false, summary)
    { return false; }
    expand_leading_scalar_snapshot(specialized)
}

/// Whether the constants of `params` fold a builtin call of `t`'s body that
/// specialization folds (`math.pow(10, places)` as 100), directly or through
/// a local declared from them, where a call of the helper written with a
/// literal there (`round(x, 2)`) groups that builtin call to keep it a call
/// (`preserve_builtin_calls`): the helper's one body cannot also be the
/// copy that folded it.
fn folds_builtin_of_written_literal(t: &Target, params: &FxHashMap<RcLocal, RValue>) -> bool {
    fn folds(value: &RValue, constant: &[RcLocal]) -> bool {
        match value {
            RValue::Call(call) | RValue::Select(Select::Call(call))
                if fold::specialization_folds(call)
                    && call.arguments.iter().any(|argument| constant.iter().any(|local| fold::reads(argument, local) > 0)) => true,
            RValue::Closure(_) => false,
            _ => !value.visit_rvalues(&mut |child| !folds(child, constant)),
        }
    }
    fn block(stmts: &[Statement], constant: &mut Vec<RcLocal>) -> bool {
        stmts.iter().any(|statement| {
            if let Statement::Assign(assign) = statement
                && assign.prefix
                && let ([LValue::Local(local)], [value]) = (assign.left.as_slice(), assign.right.as_slice())
                && constant.iter().any(|read| fold::reads(value, read) > 0)
            {
                constant.push(local.clone());
            }
            !visit_stmt_rvalues(statement, &mut |value| !folds(value, constant))
                || nested_blocks(statement).iter().any(|nested| block(&nested.lock().0, constant))
        })
    }
    let mut constant: Vec<RcLocal> = t.param_order.iter().enumerate()
        .filter(|(index, param)| matches!(params.get(*param), Some(RValue::Literal(_))) && t.captures.literal_argument(&t.f_local, *index))
        .map(|(_, param)| param.clone())
        .collect();
    !constant.is_empty() && block(&t.pat, &mut constant)
}

/// The number constants `pat` refers to, its function literals' aside.
fn pattern_numbers(pat: &[Statement]) -> FxHashSet<u64> {
    fn numbers_in(value: &RValue, numbers: &mut FxHashSet<u64>) {
        match value {
            RValue::Literal(Literal::Number(number)) => {
                numbers.insert(number.to_bits());
            }
            RValue::Closure(_) => {}
            _ => {
                value.visit_rvalues(&mut |child| {
                    numbers_in(child, numbers);
                    true
                });
            }
        }
    }
    fn block(stmts: &[Statement], numbers: &mut FxHashSet<u64>) {
        for statement in stmts {
            visit_stmt_rvalues(statement, &mut |rvalue| {
                numbers_in(rvalue, numbers);
                true
            });
            for nested in nested_blocks(statement) {
                block(&nested.lock().0, numbers);
            }
        }
    }
    let mut numbers = FxHashSet::default();
    block(pat, &mut numbers);
    numbers
}

/// The top-level statements of `pat` constant arguments fold away through
/// its declarations from parameters alone: each such declaration Luau
/// folds (`local factor = math.pow(10, places)`, and one from those in
/// turn), and each `if` whose condition they decide. Constants put them
/// into their reads ([`fold_constant_locals`]). With whether the first
/// statement is one.
fn foldable_statements(pat: &[Statement], params: &FxHashSet<RcLocal>) -> (usize, bool) {
    let no_helpers = fold::PureHelpers::default();
    let mut folded: Vec<RcLocal> = Vec::new();
    let constant = |local: &RcLocal, folded: &[RcLocal]| params.contains(local) || folded.contains(local);
    let decided = |value: &RValue, folded: &[RcLocal]| {
        params.iter().chain(folded).any(|local| fold::reads(value, local) > 0)
            && fold::foldable(value, &|local| constant(local, folded), &no_helpers)
    };
    let mut count = 0;
    let mut head = false;
    for (index, statement) in pat.iter().enumerate() {
        let folds = match statement {
            Statement::Assign(assign) if assign.prefix && !assign.parallel => {
                if let ([LValue::Local(local)], [value]) = (assign.left.as_slice(), assign.right.as_slice())
                    && !matches!(value, RValue::Literal(_) | RValue::Local(_) | RValue::Closure(_))
                    && decided(value, &folded)
                {
                    folded.push(local.clone());
                    true
                } else {
                    false
                }
            }
            Statement::If(branch) => !folded.is_empty() && decided(&branch.condition, &folded),
            _ => false,
        };
        count += usize::from(folds);
        head |= folds && index == 0;
    }
    (count, head)
}

/// The pattern with each local it declares from parameters alone (`local
/// key = `LastApplied{name}``) put where it is read, to seed through: a
/// constant argument made such a local constant in the copy, where Luau
/// folded it into its reads (`state.LastAppliedEnabled`,
/// [`fold_constant_locals`]). `None` where the pattern declares none.
fn through_parameter_locals(t: &Target) -> Option<Vec<Statement>> {
    let mut locals = FxHashMap::default();
    for statement in &t.pat {
        if let Statement::Assign(assign) = statement
            && let (true, false, [LValue::Local(local)], [value]) = (assign.prefix, assign.parallel, assign.left.as_slice(), assign.right.as_slice())
            && !matches!(value, RValue::Literal(_) | RValue::Local(_) | RValue::Closure(_))
            && let reads = value.values_read()
            && !reads.is_empty()
            && reads.iter().all(|read| t.params.contains(*read))
        {
            locals.insert(local.clone(), value.clone());
        }
    }
    if locals.is_empty() {
        return None;
    }
    let mut pattern = t.canon_pat();
    drop_declarations(&mut pattern, &locals);
    specialize_block(&mut pattern, &locals);
    specialize_lvalue_keys(&mut pattern, &locals);
    Some(pattern)
}

/// Luau folds a local nothing assigns again whose value is constant: one a
/// constant argument made so (`local key = `LastApplied{name}`` given
/// `"Enabled"`) is only that constant where the copy reads it, its
/// declaration gone. Folds those of `stmts`, a specialization of
/// `pattern`, and what they make constant in turn; the helper's own
/// constant declarations stay, as its bytecode kept them. `false` where a
/// read is left that no constant took.
fn fold_constant_locals(stmts: &mut Vec<Statement>, pattern: &[Statement]) -> bool {
    let mut own = FxHashMap::default();
    constant_declarations(pattern, &mut own);
    loop {
        let mut constants = FxHashMap::default();
        constant_declarations(stmts, &mut constants);
        constants.retain(|local, _| {
            !own.contains_key(local) && assignments(stmts, local) == 1 && !closures_capture_any(stmts, std::slice::from_ref(local))
        });
        if constants.is_empty() {
            return true;
        }
        drop_declarations(stmts, &constants);
        specialize_block(stmts, &constants);
        specialize_lvalue_keys(stmts, &constants);
        if constants.keys().any(|local| local_queries::reads(stmts, local)) {
            return false;
        }
    }
}

/// The copy as the decompiler shows it: SSA puts the constant a local of
/// the copy holds where it is read (`local text = "Gift Box"; text ..=
/// "es"`, once the constants pruned the branch around the store, is
/// `"Gift Boxes"` in place). Propagates the locals of `stmts` every store
/// of which is a statement of its own giving a constant; `false` where
/// there are none, or a read is left that no constant took.
fn propagate_literal_locals(stmts: &mut Vec<Statement>) -> bool {
    fn store_of(statement: &Statement) -> Option<&RcLocal> {
        match statement {
            Statement::Assign(assign) if !assign.parallel && !assign.compound && assign.right.len() == 1 => match assign.left.as_slice() {
                [LValue::Local(local)] => Some(local),
                _ => None,
            },
            _ => None,
        }
    }
    let mut candidates: FxHashSet<RcLocal> = stmts
        .iter()
        .filter(|statement| matches!(statement, Statement::Assign(assign) if assign.prefix))
        .filter_map(store_of)
        .cloned()
        .collect();
    candidates.retain(|local| {
        assignments(stmts, local) == stmts.iter().filter(|statement| store_of(statement) == Some(local)).count()
            && !closures_capture_any(stmts, std::slice::from_ref(local))
    });
    // The constant each store gives, in order: a local one of whose stores
    // gives none is left, and what read it.
    let values = loop {
        let mut known = FxHashMap::default();
        let mut stores = Vec::new();
        let mut failed = None;
        for statement in stmts.iter() {
            let Some(local) = store_of(statement).filter(|local| candidates.contains(*local)) else { continue };
            let Statement::Assign(assign) = statement else { unreachable!() };
            let mut value = assign.right[0].clone();
            specialize_rvalue(&mut value, &known);
            let value = value.reduce();
            if !matches!(value, RValue::Literal(_)) {
                failed = Some(local.clone());
                break;
            }
            known.insert(local.clone(), value.clone());
            stores.push(value);
        }
        match failed {
            Some(local) => {
                candidates.remove(&local);
            }
            None => break stores,
        }
    };
    if candidates.is_empty() {
        return false;
    }
    let mut known = FxHashMap::default();
    let mut values = values.into_iter();
    let mut out = Vec::with_capacity(stmts.len());
    for statement in std::mem::take(stmts) {
        if let Some(local) = store_of(&statement).filter(|local| candidates.contains(*local)) {
            known.insert(local.clone(), values.next().unwrap());
            continue;
        }
        let mut one = vec![statement];
        specialize_block(&mut one, &known);
        specialize_lvalue_keys(&mut one, &known);
        out.extend(one);
    }
    *stmts = out;
    !candidates.iter().any(|local| local_queries::reads(stmts, local))
}

/// `local x = K` of `stmts`, `K` a constant Luau folds, at any depth.
fn constant_declarations(stmts: &[Statement], out: &mut FxHashMap<RcLocal, RValue>) {
    for statement in stmts {
        if let Statement::Assign(assign) = statement
            && assign.prefix
            && !assign.parallel
            && !assign.compound
            && let ([LValue::Local(local)], [value @ RValue::Literal(Literal::Nil | Literal::Boolean(_) | Literal::Number(_) | Literal::String(_))]) =
                (assign.left.as_slice(), assign.right.as_slice())
        {
            out.insert(local.clone(), value.clone());
        }
        for block in nested_blocks(statement) {
            constant_declarations(&block.lock().0, out);
        }
    }
}

/// How many assignments of `stmts` write `local`, at any depth.
fn assignments(stmts: &[Statement], local: &RcLocal) -> usize {
    stmts
        .iter()
        .map(|statement| {
            let own = matches!(statement, Statement::Assign(assign) if assign.left.iter().any(|left| matches!(left, LValue::Local(written) if written == local)));
            own as usize + nested_blocks(statement).iter().map(|block| assignments(&block.lock().0, local)).sum::<usize>()
        })
        .sum()
}

fn drop_declarations(stmts: &mut Vec<Statement>, locals: &FxHashMap<RcLocal, RValue>) {
    stmts.retain(|statement| {
        !matches!(statement, Statement::Assign(assign) if assign.prefix && matches!(assign.left.as_slice(), [LValue::Local(local)] if locals.contains_key(local)))
    });
    for statement in stmts.iter() {
        for block in nested_blocks(statement) {
            drop_declarations(&mut block.lock().0, locals);
        }
    }
}

/// [`specialize_block`] of what an assignment indexes (`p[key] = v`).
fn specialize_lvalue_keys(stmts: &mut [Statement], bindings: &FxHashMap<RcLocal, RValue>) {
    for statement in stmts.iter_mut() {
        if let Statement::Assign(assign) = statement {
            for left in &mut assign.left {
                if let LValue::Index(index) = left {
                    specialize_rvalue(&mut index.left, bindings);
                    specialize_rvalue(&mut index.right, bindings);
                }
            }
        }
        for block in nested_blocks(statement) {
            specialize_lvalue_keys(&mut block.lock().0, bindings);
        }
    }
}

/// `site`: the result binding the window's store fixes, if any
/// ([`match_assigned_value`]); only its `result` and `assigned` are read.
fn try_seeded_specialization(t: &Target, cwin: &[Statement], current_func: Option<FnPtr>, site: &Bindings) -> Option<Unified> {
    if !t.specializable || t.params.is_empty() {
        return None;
    }

    let mut seed = Bindings::default();
    seed_unify_block(t, &t.pat, cwin, &mut seed);
    let complete_seed = |seed: &Bindings| seed.params.values().any(|value| matches!(value, RValue::Literal(_)))
        && t.param_order.iter().all(|param| seed.params.contains_key(param) || t.unread.contains(param));
    if !complete_seed(&seed) && t.kind == TKind::Void && t.orphan.is_none()
        && specializable_leading_concat(&t.pat, &t.params, &t.captures)
    {
        let mut seed_pattern = t.canon_pat();
        if expand_leading_scalar_snapshot(&mut seed_pattern) {
            seed = Bindings::default();
            seed_unify_block(t, &seed_pattern, cwin, &mut seed);
        }
    }
    if !complete_seed(&seed)
        && let Some(aligned) = seed_aligned(t, cwin)
    {
        seed = aligned;
    }
    if !complete_seed(&seed)
        && let Some(through) = through_parameter_locals(t)
    {
        // Through them, a value of parameters alone meets a number of the
        // copy where the constants folded it (`math.pow(10, places)` as 100).
        let no_helpers = fold::PureHelpers::default();
        let helpers = t.fold.as_deref().unwrap_or(&no_helpers);
        let mut deep = Bindings::default();
        seed_unify_block_in(&MatchCtx { fold: Some(helpers), ..t.ctx() }, &through, cwin, &mut deep);
        if solve_seed_equations(t, &mut deep, helpers).is_some() && complete_seed(&deep) {
            seed = deep;
        }
    }
    // A truth the copy's select kept (`flag and 0 or 1` as `1`) is the
    // falsy argument a reader expects of the parameter, as `seed_aligned`
    // gives it.
    for param in seed.truths.clone() {
        if matches!(seed.params.get(&param), Some(RValue::Literal(Literal::Nil))) {
            let literal = falsy_argument(t, &param);
            if literal == Literal::Nil {
                if !seed.left_out.contains(&param) { seed.left_out.push(param.clone()); }
            } else {
                seed.params.insert(param, RValue::Literal(literal));
            }
        }
    }
    if !seed
        .params
        .values()
        .any(|value| matches!(value, RValue::Literal(_)))
    {
        return None;
    }
    // A parameter only a branch the constants dropped reads (`slot` where
    // `kind` is "Stats"): passed `nil`, which nothing then reads.
    let missing: Vec<RcLocal> = t.param_order.iter().filter(|param| !seed.params.contains_key(*param) && !t.unread.contains(*param)).cloned().collect();
    if !missing.is_empty() {
        let mut probe = t.canon_pat();
        specialize_block(&mut probe, &seed.params);
        if !fold_constant_locals(&mut probe, &t.pat) || missing.iter().any(|param| local_queries::reads(&probe, param)) {
            return None;
        }
        for param in missing {
            seed.params.insert(param, RValue::Literal(Literal::Nil));
        }
    }
    // Seeding intentionally tolerates structural mismatches, but substituting a
    // repeated identity-producing argument (`{}` / closure-valued if-expression)
    // would erase the exact unifier's per-occurrence identity guard: two separate
    // constructors in the candidate could collapse to one `f({})` argument.
    if seed
        .params
        .iter()
        .any(|(param, value)| is_identity_producing(value) && count_local_reads(&t.pat, param) > 1)
    {
        return None;
    }

    // `canon` deep-copies every block-bearing statement, avoiding mutation of
    // the recovered function body's shared Arcs while we prune constant arms.
    if folds_builtin_of_written_literal(t, &seed.params) {
        return refused("folded_builtin_of_written_literal");
    }
    let mut specialized = t.canon_pat();
    specialize_block(&mut specialized, &seed.params);
    if !fold_constant_locals(&mut specialized, &t.pat) {
        return None;
    }
    fold_specialized_table_stores(&mut specialized);
    call_unread_specialized_locals(&mut specialized);
    let mut specialized = canon(&specialized);

    let fresh = || Bindings { params: seed.params.clone(), result: site.result.clone(), assigned: site.assigned, ..Bindings::default() };
    let mut verified = fresh();
    if unify_block(t, &specialized, cwin, &mut verified).is_err() {
        // Literal substitution can make an earlier scalar or callee snapshot
        // redundant. The ordinary pattern still needs it. Only mutate this owned specialized pattern;
        // nested Function bodies remain shared and must not be traversed.
        // Detached orphan bodies (including their nested captures) are absent
        // from the full-tree census until a proven call materializes them.
        let snapshots = t.orphan.is_none() && {
            let concat = fold_specialized_leading_concat(t, &mut specialized);
            let imports = crate::fold_import_callees::fold_specialized_import_callees(&mut specialized, &t.captures);
            concat || imports
        };
        verified = fresh();
        if !snapshots || unify_block(t, &specialized, cwin, &mut verified).is_err() {
            if !propagate_literal_locals(&mut specialized) {
                return None;
            }
            specialized = canon(&specialized);
            verified = fresh();
            unify_block(t, &specialized, cwin, &mut verified).ok()?;
        }
    }
    // The copy reads its arguments where the body specialized to its
    // constants alone reads them: the code they folded away
    // (`math.pow(10, places)`) ran nothing before.
    let constants: FxHashMap<RcLocal, RValue> =
        seed.params.iter().filter(|(_, value)| matches!(value, RValue::Literal(_))).map(|(p, v)| (p.clone(), v.clone())).collect();
    let mut reading = t.canon_pat();
    specialize_block(&mut reading, &constants);
    let leading = if fold_constant_locals(&mut reading, &t.pat) { t.leading_reads_of(&reading) } else { t.leading().clone() };
    let mut unified = finish_unified_reading(t, cwin, verified, current_func, &leading)?;
    while matches!(unified.args.last(), Some(RValue::Literal(Literal::Nil)))
        && seed.left_out.contains(&t.param_order[unified.args.len() - 1])
    {
        unified.args.pop();
    }
    // A constant inferred from a branch's truth alone: weighed, and checked
    // against a pruned branch following the window, as a variant's.
    if unified.inferred.is_none() {
        unified.inferred = seed.truths.first().cloned();
    }
    if !specialization_is_honest(t, cwin, &unified.args) {
        return refused("specialization_no_larger_than_call");
    }
    Some(unified)
}

/// Honesty refusal for a specialized match (Tier B, [`try_seeded_specialization`],
/// [`try_inferred_constant`]): the rebuilt call claims the helper ran with
/// constants its copy folded away. Exact either way, but worth claiming only
/// where the copy is larger than the call standing for it, an import path
/// (`table.clone`) counting as the one load it is. A copy no larger keeps its
/// code: `table.clone(t)` never becomes `Copy(t, false)`, not even inside
/// the copy of another helper (`DeepCopy`'s `table.clone(tbl)`).
fn specialization_is_honest(t: &Target, cwin: &[Statement], args: &[RValue]) -> bool {
    fn nodes(value: &RValue) -> usize {
        if is_import_path(value) {
            return 1;
        }
        if let RValue::Closure(closure) = value {
            return 1 + closure.function.0.lock().body.0.iter().map(statement_nodes).sum::<usize>();
        }
        let mut count = 1;
        value.visit_rvalues(&mut |child| {
            count += nodes(child);
            true
        });
        count
    }
    fn statement_nodes(statement: &Statement) -> usize {
        let mut count = 1;
        visit_stmt_rvalues(statement, &mut |value| {
            count += nodes(value);
            true
        });
        let blocks: Vec<&Arc<Mutex<Block>>> = match statement {
            Statement::If(branch) => vec![&branch.then_block, &branch.else_block],
            Statement::While(node) => vec![&node.block],
            Statement::Repeat(node) => vec![&node.block],
            Statement::NumericFor(node) => vec![&node.block],
            Statement::GenericFor(node) => vec![&node.block],
            _ => Vec::new(),
        };
        count + blocks.into_iter().map(|block| block.lock().0.iter().map(statement_nodes).sum::<usize>()).sum::<usize>()
    }
    let window: usize = cwin.iter().map(statement_nodes).sum();
    // `f(args)` as a statement, or the value of the store a value window
    // ends with: the statement, the call, its callee and its arguments.
    let call = 2 + usize::from(t.kind == TKind::Value) + args.iter().map(nodes).sum::<usize>();
    window > call
}

/// The most truth-tested parameters a constant is inferred for.
const MAX_TRUTH_PARAMS: usize = 2;

/// A constant argument whose every read Luau folded (`visible and 0 or 1`
/// with `false` is `1`) leaves nothing at the site to bind. Its truth is what
/// the folding read, so `true` or a false value stands for it, whichever
/// specializes the body into exactly the copy, the other parameters bound by
/// the exact unification; where a true and a false value both do, the copy
/// says nothing. A false value is `nil` (left out when last) for a parameter
/// whose value is read too (`parent or root`), as for an argument left out,
/// else `false` (a flag); the other one where that fails (`p and x` keeps
/// it). One parameter per call, from targets with at most
/// [`MAX_TRUTH_PARAMS`]; the specializations are built once per target.
fn try_inferred_constant(t: &Target, cwin: &[Statement], current_func: Option<FnPtr>) -> Option<Unified> {
    if t.truth_params.is_empty() || t.truth_params.len() > MAX_TRUTH_PARAMS {
        return None;
    }
    for (index, param) in t.truth_params.iter().enumerate() {
        let optional = t.optional_params.contains(param);
        let truthy = try_truth(t, cwin, current_func, index, InferredTruth::True);
        // A flag passed last that only switches extra work on reads `nil`
        // alike: left out where `nil` gives the copy too ([`omittable`]).
        let preferred = if falsy_argument(t, param) == Literal::Nil { InferredTruth::Nil } else { InferredTruth::False };
        let other = if preferred == InferredTruth::Nil { InferredTruth::False } else { InferredTruth::Nil };
        let falsy = try_truth(t, cwin, current_func, index, preferred)
            .or_else(|| try_truth(t, cwin, current_func, index, other));
        match (truthy, falsy) {
            // An argument left out where any constant gives the copy (`typeof(d)
            // == "string"` folded alike for `nil` and `true`): the call reads
            // as the copy's source did, without it.
            (Some(_), Some(unified)) if optional && t.trailing(param) => return Some(unified),
            (Some(_), Some(_)) => return None,
            (Some(unified), None) | (None, Some(unified)) => return Some(unified),
            (None, None) => {}
        }
    }
    try_site_constant(t, cwin, current_func)
}

/// A constant argument the copy shows where the helper reads the parameter
/// after testing its type, which Luau folded (`return if typeof(d) ==
/// "string" then d else ""` storing `"fallback"`): a literal of the site
/// the helper's body holds nowhere, tried for each such parameter, is it
/// where it alone specializes the body into the copy exactly
/// (`pickAsset("shop", "icon", "fallback")`).
fn try_site_constant(t: &Target, cwin: &[Statement], current_func: Option<FnPtr>) -> Option<Unified> {
    const MAX_CANDIDATES: usize = 4;
    fn each_value(stmts: &[Statement], visit: &mut impl FnMut(&RValue)) {
        for statement in stmts {
            statement.traverse_rvalues_ref(&mut |value| visit(value));
            for block in nested_blocks(statement) {
                each_value(&block.lock().0, visit);
            }
        }
    }
    let tested = t
        .tested_params
        .get_or_init(|| {
            t.truth_params
                .iter()
                .filter(|param| {
                    let mut found = false;
                    each_value(&t.pat, &mut |value| found |= type_tested_param(value) == Some(*param));
                    found
                })
                .cloned()
                .collect()
        })
        .clone();
    if tested.is_empty() {
        return None;
    }
    let own = t.own_literals.get_or_init(|| {
        let mut own: Vec<Literal> = Vec::new();
        each_value(&t.pat, &mut |value| {
            if let RValue::Literal(literal) = value {
                own.push(literal.clone());
            }
        });
        own
    });
    let mut candidates: Vec<Literal> = Vec::new();
    each_value(cwin, &mut |value| {
        if let RValue::Literal(literal @ (Literal::String(_) | Literal::Number(_))) = value
            && !own.contains(literal)
            && !candidates.contains(literal)
        {
            candidates.push(literal.clone());
        }
    });
    if candidates.is_empty() || candidates.len() > MAX_CANDIDATES {
        return None;
    }
    let mut found = None;
    for param in &tested {
        for literal in &candidates {
            let mut specialized = t.canon_pat();
            specialize_block(&mut specialized, &FxHashMap::from_iter([(param.clone(), RValue::Literal(literal.clone()))]));
            let specialized = canon(&specialized);
            if specialized.len() != cwin.len() || !charge_unify(t, cwin) {
                continue;
            }
            let mut bindings = Bindings::default();
            if unify_block(t, &specialized, cwin, &mut bindings).is_err() || bindings.params.contains_key(param) {
                continue;
            }
            bindings.params.insert(param.clone(), RValue::Literal(literal.clone()));
            let Some(mut unified) = finish_unified(t, cwin, bindings, current_func) else { continue };
            unified.inferred = Some(param.clone());
            if found.is_some() {
                return None;
            }
            found = Some(unified);
        }
    }
    let unified = found?;
    if !specialization_is_honest(t, cwin, &unified.args) {
        return refused("specialization_no_larger_than_call");
    }
    Some(unified)
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum InferredTruth {
    True,
    False,
    Nil,
    /// A flag passed last as `false` that only switches extra work on,
    /// left out of the call ([`omittable`]): `nil` in the body.
    Omitted,
}

impl InferredTruth {
    fn literal(self) -> Literal {
        match self {
            InferredTruth::True => Literal::Boolean(true),
            InferredTruth::False => Literal::Boolean(false),
            InferredTruth::Nil | InferredTruth::Omitted => Literal::Nil,
        }
    }
}

/// The false argument a call passes for a truth parameter its copy kept no
/// trace of: `nil`, left out when last, for an optional one or a flag that
/// only switches extra work on ([`omittable`]); else `false`, what a reader
/// expects of a setter (`setVisible(p, false)` for `visible and 0 or 1`).
fn falsy_argument(t: &Target, param: &RcLocal) -> Literal {
    if t.optional_params.contains(param) || omittable(t, param) { Literal::Nil } else { Literal::Boolean(false) }
}

/// Whether a constant `false` inferred for truth parameter `param` of `t`
/// may be left out of the call (plan E2, rule (c)): the last parameter the
/// body reads, not the first (a call keeps an argument, which Luau's
/// inliner needs to weigh the others as constants), and one that only
/// switches extra work on ([`enables_only`]). Leaving it out is exact where
/// `nil` gives the same copy, which the caller checks.
fn omittable(t: &Target, param: &RcLocal) -> bool {
    !t.optional_params.contains(param)
        && t.param_order.iter().position(|other| other == param).is_some_and(|at| at > 0)
        && t.trailing(param)
        && enables_only(&t.pat, param)
}

/// `t`'s body with truth parameter `index` given `truth`, unified exactly
/// against `cwin`. Nothing of the site vouched for that constant: the body
/// it leaves must still pass the collection floor (`anchor_score`, arguments
/// not counted), or a helper doing nothing for it would match anywhere.
fn try_truth(
    t: &Target,
    cwin: &[Statement],
    current_func: Option<FnPtr>,
    index: usize,
    truth: InferredTruth,
) -> Option<Unified> {
    let param = &t.truth_params[index];
    let specialized = t
        .specializations
        .borrow_mut()
        .entry((index, truth))
        .or_insert_with(|| {
            // `canon` deep-copies every block-bearing statement, avoiding
            // mutation of the recovered function body's shared Arcs.
            let mut specialized = t.canon_pat();
            let bindings = FxHashMap::from_iter([(param.clone(), RValue::Literal(truth.literal()))]);
            specialize_block(&mut specialized, &bindings);
            let specialized = canon(&specialized);
            // Below the floor only for a helper line evidence admits.
            (!specialized.is_empty() && (t.evidence || anchor_score(&specialized, &t.param_order) >= 2))
                .then(|| std::rc::Rc::new(specialized))
        })
        .clone()?;
    if specialized.len() != cwin.len() || !charge_unify(t, cwin) {
        return None;
    }
    let mut bindings = Bindings::default();
    unify_block(t, &specialized, cwin, &mut bindings).ok()?;
    // A read the specialization kept (a function literal's capture) holds
    // the argument the site passed, which the constant is not.
    if bindings.params.contains_key(param) {
        return refused("constant_parameter_still_read");
    }
    bindings.params.insert(param.clone(), RValue::Literal(truth.literal()));
    let mut unified = finish_unified(t, cwin, bindings, current_func)?;
    unified.inferred = Some(param.clone());
    // A `nil` supplied last is an argument left out.
    if truth == InferredTruth::Nil
        && matches!(unified.args.last(), Some(RValue::Literal(Literal::Nil)))
        && t.param_order.get(unified.args.len() - 1) == Some(param)
    {
        unified.args.pop();
    }
    if !specialization_is_honest(t, cwin, &unified.args) {
        return refused("specialization_no_larger_than_call");
    }
    Some(unified)
}

/// Whether `param` only switches extra work on: every read of it is the
/// whole condition of an `if` without `else` (`if sizeText then ... end`).
/// Passed `false`, such a flag reads as left out, which is how an option is
/// usually written (`SetText(obj, label, text)`); any other use (`if not
/// force`, `if active then ... else`, `visible and 0 or 1`) makes `false`
/// the argument a reader expects (`bindJumpAction(false)`).
fn enables_only(pattern: &[Statement], param: &RcLocal) -> bool {
    fn guards(stmts: &[Statement], param: &RcLocal) -> usize {
        stmts
            .iter()
            .map(|statement| {
                let own = matches!(statement, Statement::If(branch)
                    if matches!(&branch.condition, RValue::Local(local) if local == param) && branch.else_block.lock().0.is_empty());
                usize::from(own) + nested_blocks(statement).iter().map(|block| guards(&block.lock().0, param)).sum::<usize>()
            })
            .sum()
    }
    let found = guards(pattern, param);
    found > 0 && count_local_reads(pattern, param) == found
}

/// The statement after a window matched with a constant inferred for `param`
/// is one that constant removed from the body, with another condition:
/// `if thread then … end; if now then thread = task.defer(…) end` for a
/// helper `startFlipbook(time)` ending `if time then thread = task.defer(…)
/// end`. The copy goes on past the window; it is a call with another
/// argument that the exact match missed, not a call with the constant.
fn continues_pruned_branch(t: &Target, param: &RcLocal, stmts: &[Statement], end: usize) -> bool {
    fn same_shape(a: &[Statement], b: &[Statement]) -> bool {
        let mut a = a.iter().filter(|s| !is_match_trivia(s));
        let mut b = b.iter().filter(|s| !is_match_trivia(s));
        loop {
            match (a.next(), b.next()) {
                (None, None) => return true,
                (Some(x), Some(y)) if std::mem::discriminant(x) == std::mem::discriminant(y) => {}
                _ => return false,
            }
        }
    }
    let Some(Statement::If(site)) = (end..stmts.len()).find(|&k| !is_match_trivia(&stmts[k])).map(|k| &stmts[k]) else {
        return false;
    };
    t.pat.iter().any(|statement| {
        matches!(statement, Statement::If(pruned)
            if reads_local(&pruned.condition, param)
                && same_shape(&pruned.then_block.lock().0, &site.then_block.lock().0)
                && same_shape(&pruned.else_block.lock().0, &site.else_block.lock().0))
    })
}

/// Parameters `pattern` reads where only their truth matters: a branch or
/// `if`-expression condition, an `and`/`or` left operand, `not`'s operand.
/// Luau's constant folding removes such a read of a constant argument.
/// Also the parameters whose value is read: the left of an `or`, or any
/// other read. In `parameters` order.
fn truth_tested_params(
    pattern: &[Statement],
    params: &FxHashSet<RcLocal>,
    parameters: &[RcLocal],
) -> (Vec<RcLocal>, Vec<RcLocal>) {
    struct Found {
        truth: FxHashSet<RcLocal>,
        valued: FxHashSet<RcLocal>,
    }
    fn truth(value: &RValue, params: &FxHashSet<RcLocal>, found: &mut Found) {
        match value {
            RValue::Local(local) if params.contains(local) => {
                found.truth.insert(local.clone());
            }
            RValue::Unary(unary) if unary.operation == UnaryOperation::Not => truth(&unary.value, params, found),
            RValue::Binary(binary) if matches!(binary.operation, BinaryOperation::And | BinaryOperation::Or) => {
                truth(&binary.left, params, found);
                truth(&binary.right, params, found);
            }
            other => {
                if let Some(param) = type_tested_param(other).filter(|param| params.contains(*param)) {
                    found.truth.insert(param.clone());
                }
                operands(other, params, found)
            }
        }
    }
    // `p or default` gives `p` itself where it is true.
    fn defaulted(binary: &Binary, params: &FxHashSet<RcLocal>, found: &mut Found) {
        if binary.operation == BinaryOperation::Or
            && let RValue::Local(local) = &*binary.left
            && params.contains(local)
        {
            found.valued.insert(local.clone());
        }
    }
    fn operands(value: &RValue, params: &FxHashSet<RcLocal>, found: &mut Found) {
        match value {
            RValue::Local(local) if params.contains(local) => {
                found.valued.insert(local.clone());
            }
            RValue::Unary(unary) if unary.operation == UnaryOperation::Not => truth(&unary.value, params, found),
            RValue::Binary(binary) if matches!(binary.operation, BinaryOperation::And | BinaryOperation::Or) => {
                defaulted(binary, params, found);
                truth(&binary.left, params, found);
                operands(&binary.right, params, found);
            }
            RValue::IfExpression(select) => {
                truth(&select.condition, params, found);
                operands(&select.then_value, params, found);
                operands(&select.else_value, params, found);
            }
            // A function literal holds the value it captures.
            RValue::Closure(closure) => {
                for upvalue in &closure.upvalues {
                    let (Upvalue::Copy(local) | Upvalue::Ref(local)) = upvalue;
                    if params.contains(local) {
                        found.valued.insert(local.clone());
                    }
                }
            }
            other => {
                other.visit_rvalues(&mut |child| {
                    operands(child, params, found);
                    true
                });
            }
        }
    }
    fn block(stmts: &[Statement], params: &FxHashSet<RcLocal>, found: &mut Found) {
        for statement in stmts {
            match statement {
                Statement::If(branch) => {
                    truth(&branch.condition, params, found);
                    block(&branch.then_block.lock().0, params, found);
                    block(&branch.else_block.lock().0, params, found);
                }
                Statement::While(node) => {
                    truth(&node.condition, params, found);
                    block(&node.block.lock().0, params, found);
                }
                Statement::Repeat(node) => {
                    block(&node.block.lock().0, params, found);
                    truth(&node.condition, params, found);
                }
                Statement::NumericFor(node) => {
                    for value in [&node.initial, &node.limit, &node.step] {
                        operands(value, params, found);
                    }
                    block(&node.block.lock().0, params, found);
                }
                Statement::GenericFor(node) => {
                    for value in &node.right {
                        operands(value, params, found);
                    }
                    block(&node.block.lock().0, params, found);
                }
                other => {
                    visit_stmt_rvalues(other, &mut |value| {
                        operands(value, params, found);
                        true
                    });
                }
            }
        }
    }
    let mut found = Found { truth: FxHashSet::default(), valued: FxHashSet::default() };
    block(pattern, params, &mut found);
    let in_order = |set: &FxHashSet<RcLocal>| parameters.iter().filter(|param| set.contains(*param)).cloned().collect();
    (in_order(&found.truth), in_order(&found.valued))
}

/// Harvest parameter bindings from structurally corresponding prefixes.  A
/// mismatch is expected for a specialized site, so failures are ignored here;
/// every harvested binding is re-checked by `unify_block` after specialization.
fn seed_unify_block(t: &Target, pattern: &[Statement], candidate: &[Statement], b: &mut Bindings) {
    seed_unify_block_in(&t.ctx(), pattern, candidate, b);
}

fn seed_unify_block_in(ctx: &MatchCtx, pattern: &[Statement], candidate: &[Statement], b: &mut Bindings) {
    for (left, right) in pattern.iter().zip(candidate) {
        seed_unify_stmt(ctx, left, right, b);
    }
    // A removed leading branch shifts the rest: align from the end too.
    if pattern.len() != candidate.len() {
        for (left, right) in pattern.iter().rev().zip(candidate.iter().rev()) {
            seed_unify_stmt(ctx, left, right, b);
        }
    }
}

/// Steps an aligned seeding may take for one window ([`seed_aligned`]).
const ALIGN_BUDGET: usize = 256;

/// Seeds for a copy whose constant arguments Luau folded through branches
/// and values ([`try_seeded_specialization`]), where the positional seeding
/// leaves a parameter unbound: the pattern is walked against the window
/// statement by statement, an `if` whose condition reads a parameter
/// standing for an `if` of the site or for one of its arms taken whole (the
/// constants decided it: `collect(1, nil, 3)` keeps `list[1] = a` and drops
/// `list[2] = b`). An aligned pair binds what it shows, a value computed
/// from parameters only that meets a number of the site gives an equation
/// (`1 * p` as `3`), and an arm taken on a bare parameter tells its truth.
/// Nothing here is trusted: the specialization these seeds give must unify
/// with the site exactly.
fn seed_aligned(t: &Target, candidate: &[Statement]) -> Option<Bindings> {
    let no_helpers = fold::PureHelpers::default();
    let helpers = t.fold.as_deref().unwrap_or(&no_helpers);
    let ctx = MatchCtx { fold: Some(helpers), ..t.ctx() };
    let mut budget = ALIGN_BUDGET;
    if !candidate.first().is_some_and(|first| may_open_specialized_copy(t, &t.pat, first, 0)) {
        return None;
    }
    let (mut b, truths) = align_seed(t, &ctx, &t.pat, None, candidate, Bindings::default(), Vec::new(), &mut budget)?;
    solve_seed_equations(t, &mut b, helpers)?;
    // A parameter only an arm's choice reads: its truth is all the copy keeps.
    for (param, truth) in truths {
        if !b.params.contains_key(&param) {
            b.truths.push(param.clone());
            let literal = if truth { Literal::Boolean(true) } else { falsy_argument(t, &param) };
            if literal == Literal::Nil {
                b.left_out.push(param.clone());
            }
            b.params.insert(param, RValue::Literal(literal));
        }
    }
    Some(b)
}

/// The parameters the seeding's equations ([`Bindings::equations`]) give,
/// bound to their constants; `None` where they hold no solution.
fn solve_seed_equations(t: &Target, b: &mut Bindings, helpers: &fold::PureHelpers) -> Option<()> {
    let equations = std::mem::take(&mut b.equations);
    if equations.is_empty() {
        return Some(());
    }
    let mut known = FxHashMap::default();
    let mut unknowns = Vec::new();
    for param in &t.param_order {
        match b.params.get(param) {
            Some(RValue::Literal(literal)) => {
                known.insert(param.clone(), fold::Value::of(literal)?);
            }
            Some(_) => {}
            None if equations.iter().any(|(pattern, _)| fold::reads(pattern, param) > 0) => unknowns.push(param.clone()),
            None => {}
        }
    }
    for (param, value) in fold::solve_equations(&equations, &known, &unknowns, helpers)? {
        b.params.entry(param).or_insert_with(|| RValue::Literal(value.literal()));
    }
    Some(())
}

/// The copy went through the SSA fold of the stores right after a table
/// constructor into it (`cfg::ssa::inline`); a store the specialization
/// brings next to its constructor, from an arm the constants took, folds the
/// same way, keyed: `local t = {}; t[1] = a` is `local t = { [1] = a }`.
/// Only appends: a store the fold would merge into a listed entry stays.
/// A local the specialization left unread (`local now = os.clock()` once
/// the branches reading `now` folded away), declared from a call: the copy
/// keeps the call alone, as a statement.
fn call_unread_specialized_locals(stmts: &mut [Statement]) {
    fn walk(stmts: &mut [Statement], reads: &FxHashSet<RcLocal>) {
        for statement in stmts.iter_mut() {
            for block in nested_blocks(statement) {
                walk(&mut block.lock().0, reads);
            }
            let Statement::Assign(declaration) = &*statement else { continue };
            let (true, [LValue::Local(local)], [value]) = (declaration.prefix, declaration.left.as_slice(), declaration.right.as_slice()) else {
                continue;
            };
            if declaration.parallel || declaration.compound || reads.contains(local) {
                continue;
            }
            *statement = match value {
                RValue::Call(call) | RValue::Select(Select::Call(call)) => Statement::Call(call.clone()),
                RValue::MethodCall(call) | RValue::Select(Select::MethodCall(call)) => Statement::MethodCall(call.clone()),
                _ => continue,
            };
        }
    }
    let mut reads = FxHashSet::default();
    collect_reads(stmts, &mut reads);
    walk(stmts, &reads);
}

fn fold_specialized_table_stores(stmts: &mut Vec<Statement>) {
    for statement in stmts.iter_mut() {
        for block in nested_blocks(statement) {
            fold_specialized_table_stores(&mut block.lock().0);
        }
    }
    let mut index = 0;
    while index < stmts.len() {
        let object = match &stmts[index] {
            Statement::Assign(assign)
                if assign.left.len() == 1 && assign.right.len() == 1 && matches!(assign.right[0], RValue::Table(_)) =>
            {
                match &assign.left[0] {
                    LValue::Local(object) => object.clone(),
                    _ => {
                        index += 1;
                        continue;
                    }
                }
            }
            _ => {
                index += 1;
                continue;
            }
        };
        while let Some(Statement::Assign(store)) = stmts.get(index + 1)
            && let ([LValue::Index(target)], [value]) = (store.left.as_slice(), store.right.as_slice())
            && matches!(target.left.as_ref(), RValue::Local(local) if *local == object)
            && !store.prefix
            && !target.right.has_side_effects()
            && !reads_local(&target.right, &object)
            && !reads_local(value, &object)
        {
            let Statement::Assign(declaration) = &stmts[index] else { unreachable!() };
            let RValue::Table(table) = &declaration.right[0] else { unreachable!() };
            let key = target.right.as_ref();
            if table.0.last().is_some_and(|(key, value)| key.is_none() && matches!(value, RValue::Call(_) | RValue::MethodCall(_) | RValue::VarArg(_)))
                || crate::ListedKeys::new(table).lists(table, key)
                || !crate::table_takes_another_key(table, key)
            {
                break;
            }
            let (key, value) = (key.clone(), value.clone());
            stmts.remove(index + 1);
            let Statement::Assign(declaration) = &mut stmts[index] else { unreachable!() };
            let RValue::Table(table) = &mut declaration.right[0] else { unreachable!() };
            table.0.push((Some(key), value));
        }
        index += 1;
    }
}

/// The site statement `local v = { ..., [k] = x }` aligned with a pattern
/// constructor of fewer entries: the declaration with the pattern's count,
/// then the other keyed entries as the stores SSA folded (`v[k] = x`).
fn unfold_site_entries(pattern: &Statement, site: &Statement) -> Option<Vec<Statement>> {
    let (Statement::Assign(left), Statement::Assign(right)) = (pattern, site) else { return None };
    let ([_], [RValue::Table(pattern_table)], [LValue::Local(object)], [RValue::Table(site_table)]) =
        (left.left.as_slice(), left.right.as_slice(), right.left.as_slice(), right.right.as_slice())
    else {
        return None;
    };
    let kept = pattern_table.0.len();
    if site_table.0.len() <= kept || site_table.0[kept..].iter().any(|(key, _)| key.is_none()) {
        return None;
    }
    let mut declaration = right.clone();
    let RValue::Table(table) = &mut declaration.right[0] else { unreachable!() };
    let stores = table.0.split_off(kept);
    let mut unfolded = vec![Statement::Assign(declaration)];
    for (key, value) in stores {
        let target = crate::Index::new(RValue::Local(object.clone()), key.unwrap());
        unfolded.push(Assign::new(vec![LValue::Index(target)], vec![value]).into());
    }
    Some(unfolded)
}

/// The parameter a condition tests bare (`p`, `not p`), and the truth that
/// takes the then arm.
fn bare_truth_test<'a>(condition: &'a RValue, params: &FxHashSet<RcLocal>) -> Option<(&'a RcLocal, bool)> {
    match condition {
        RValue::Local(local) if params.contains(local) => Some((local, true)),
        RValue::Unary(unary) if unary.operation == UnaryOperation::Not => match unary.value.as_ref() {
            RValue::Local(local) if params.contains(local) => Some((local, false)),
            _ => None,
        },
        _ => None,
    }
}

/// `c and a or b` where `c` is a bare parameter or its `not`: the
/// parameter, whether `c` is it itself, and the two arms.
fn parameter_select<'a>(value: &'a RValue, params: &FxHashSet<RcLocal>) -> Option<(&'a RcLocal, bool, &'a RValue, &'a RValue)> {
    let RValue::Binary(or) = value else { return None };
    let RValue::Binary(and) = or.left.as_ref() else { return None };
    if or.operation != BinaryOperation::Or || and.operation != BinaryOperation::And {
        return None;
    }
    let (param, positive) = bare_truth_test(&and.left, params)?;
    Some((param, positive, &and.right, &or.right))
}

/// What follows a run of pattern statements being aligned ([`align_seed`]).
struct AlignRest<'a> {
    statements: &'a [Statement],
    then: Option<&'a AlignRest<'a>>,
}

/// [`seed_aligned`]'s walk: the bindings and truths of the first alignment
/// of all of `pattern`, then of what follows it, with all of `candidate`.
#[allow(clippy::too_many_arguments)]
fn align_seed(
    t: &Target,
    ctx: &MatchCtx,
    pattern: &[Statement],
    then: Option<&AlignRest>,
    candidate: &[Statement],
    b: Bindings,
    truths: Vec<(RcLocal, bool)>,
    budget: &mut usize,
) -> Option<(Bindings, Vec<(RcLocal, bool)>)> {
    *budget = budget.checked_sub(1)?;
    let Some((head, rest)) = pattern.split_first() else {
        return match then {
            Some(next) => align_seed(t, ctx, next.statements, next.then, candidate, b, truths, budget),
            None => candidate.is_empty().then_some((b, truths)),
        };
    };
    // A value pattern's last `return` is the site's result, which the exact
    // unification maps: none, or the store of it a value form adds.
    if let Statement::Return(ret) = head
        && rest.is_empty()
        && then.is_none()
    {
        return match candidate {
            [] => Some((b, truths)),
            [Statement::Assign(store)] if ret.values.len() == 1 && store.left.len() == 1 && store.right.len() == 1 => {
                let mut b = b;
                seed_unify_values(ctx, &ret.values, &store.right, &mut b);
                Some((b, truths))
            }
            _ => None,
        };
    }
    if let Statement::If(branch) = head
        && t.params.iter().any(|param| fold::reads(&branch.condition, param) > 0)
    {
        if let Some((Statement::If(_), site_rest)) = candidate.split_first() {
            let mut aligned = b.clone();
            seed_unify_stmt(ctx, head, &candidate[0], &mut aligned);
            if let Some(found) = align_seed(t, ctx, rest, then, site_rest, aligned, truths.clone(), budget) {
                return Some(found);
            }
        }
        let after = AlignRest { statements: rest, then };
        for taken in [true, false] {
            let mut truths = truths.clone();
            if let Some((param, then_truth)) = bare_truth_test(&branch.condition, &t.params) {
                let truth = then_truth == taken;
                if truths.iter().any(|(known, value)| known == param && *value != truth) {
                    continue;
                }
                truths.push((param.clone(), truth));
            }
            // An arm taken on `p == K` tells `p` is `K` (`kind == "Stats"`).
            let mut b = b.clone();
            if let Some((param, literal, equal_when)) = equality_test(&branch.condition, &t.params)
                && equal_when == taken
            {
                match b.params.get(param) {
                    Some(RValue::Literal(bound)) if bound != literal => continue,
                    Some(_) => {}
                    None => {
                        b.params.insert(param.clone(), RValue::Literal(literal.clone()));
                    }
                }
            }
            let arm = if taken { branch.then_block.lock().0.clone() } else { branch.else_block.lock().0.clone() };
            // An arm leaving the function ends the copy.
            let next = (!sequence_has_terminal_tail(&arm)).then_some(&after);
            if let Some(found) = align_seed(t, ctx, &arm, next, candidate, b, truths, budget) {
                return Some(found);
            }
        }
        return None;
    }
    let (site, site_rest) = candidate.split_first()?;
    if let Some(unfolded) = unfold_site_entries(head, site) {
        let site_rest = unfolded.into_iter().chain(site_rest.iter().cloned()).collect::<Vec<_>>();
        let mut b = b;
        seed_unify_stmt(ctx, head, &site_rest[0], &mut b);
        return align_seed(t, ctx, rest, then, &site_rest[1..], b, truths, budget);
    }
    if !same_skeleton(head, site) {
        return None;
    }
    let mut b = b;
    seed_unify_stmt(ctx, head, site, &mut b);
    align_seed(t, ctx, rest, then, site_rest, b, truths, budget)
}

/// `p == K` / `K ~= p` of a parameter and a literal: the parameter, the
/// literal, and the truth of the condition where `p` is `K`.
fn equality_test<'a>(condition: &'a RValue, params: &FxHashSet<RcLocal>) -> Option<(&'a RcLocal, &'a Literal, bool)> {
    let RValue::Binary(binary) = condition else { return None };
    let equal_when = match binary.operation {
        BinaryOperation::Equal => true,
        BinaryOperation::NotEqual => false,
        _ => return None,
    };
    match (binary.left.as_ref(), binary.right.as_ref()) {
        // A `nil` test is an optional parameter's, left to its truth.
        (RValue::Local(param), RValue::Literal(literal)) | (RValue::Literal(literal), RValue::Local(param))
            if params.contains(param) && *literal != Literal::Nil =>
        {
            Some((param, literal, equal_when))
        }
        _ => None,
    }
}

/// Whether a pattern statement and a site statement can be one statement
/// whatever constants their values folded: the same kind, writing to the
/// same kind of place or calling the same kind of function, where literal
/// keys and names agree.
fn same_skeleton(pattern: &Statement, site: &Statement) -> bool {
    fn path(pattern: &RValue, site: &RValue) -> bool {
        match (pattern, site) {
            (RValue::Local(_), RValue::Local(_)) => true,
            (RValue::Global(a), RValue::Global(b)) => a == b,
            (RValue::Index(a), RValue::Index(b)) => path(&a.left, &b.left) && key(&a.right, &b.right),
            _ => false,
        }
    }
    fn key(pattern: &RValue, site: &RValue) -> bool {
        match (pattern, site) {
            (RValue::Literal(a), RValue::Literal(b)) => a == b,
            _ => true,
        }
    }
    fn place(pattern: &LValue, site: &LValue) -> bool {
        match (pattern, site) {
            (LValue::Local(_), LValue::Local(_)) => true,
            (LValue::Global(a), LValue::Global(b)) => a == b,
            (LValue::Index(a), LValue::Index(b)) => path(&a.left, &b.left) && key(&a.right, &b.right),
            _ => false,
        }
    }
    match (pattern, site) {
        (Statement::Assign(left), Statement::Assign(right)) => {
            left.prefix == right.prefix
                && left.parallel == right.parallel
                && left.left.len() == right.left.len()
                && left.right.len() == right.right.len()
                && left.left.iter().zip(&right.left).all(|(pattern, site)| place(pattern, site))
        }
        (Statement::Call(left), Statement::Call(right)) => {
            left.arguments.len() == right.arguments.len() && path(&left.value, &right.value)
        }
        (Statement::MethodCall(left), Statement::MethodCall(right)) => {
            left.method == right.method && left.arguments.len() == right.arguments.len()
        }
        (Statement::Return(left), Statement::Return(right)) => left.values.len() == right.values.len(),
        (left, right) => std::mem::discriminant(left) == std::mem::discriminant(right),
    }
}

/// Whether `site` can open a copy of `pattern` some constants folded: as its
/// first statement, or as the first statement of an arm of a leading `if`
/// on a parameter (or of what follows such an `if`).
fn may_open_specialized_copy(t: &Target, pattern: &[Statement], site: &Statement, depth: usize) -> bool {
    let Some((head, rest)) = pattern.split_first() else { return false };
    if let Statement::If(branch) = head
        && t.params.iter().any(|param| fold::reads(&branch.condition, param) > 0)
    {
        return matches!(site, Statement::If(_))
            || depth < 4
                && (may_open_specialized_copy(t, &branch.then_block.lock().0, site, depth + 1)
                    || may_open_specialized_copy(t, &branch.else_block.lock().0, site, depth + 1)
                    || may_open_specialized_copy(t, rest, site, depth + 1));
    }
    same_skeleton(head, site)
}

fn seed_unify_values(ctx: &MatchCtx, pattern: &[RValue], candidate: &[RValue], b: &mut Bindings) {
    for (left, right) in pattern.iter().zip(candidate) {
        seed_unify_value(ctx, left, right, b);
    }
}

/// [`seed_unify_values`] of one value: where the exact unification stops,
/// the bindings a constant argument's folding still shows.
fn seed_unify_value(ctx: &MatchCtx, pattern: &RValue, candidate: &RValue, b: &mut Bindings) {
    if unify_rvalue(ctx, pattern, candidate, b).is_ok() {
        return;
    }
    match (pattern, candidate) {
        // `p or "N/A"` folded to the constant passed: that constant.
        (RValue::Binary(Binary { operation: BinaryOperation::Or, left: param, right: default, .. }), RValue::Literal(literal))
            if let (RValue::Local(param), RValue::Literal(default)) = (&**param, &**default)
                && ctx.params.contains(param)
                && literal != default
                && crate::select_value::known_truthy(candidate) =>
        {
            b.params.entry(param.clone()).or_insert_with(|| candidate.clone());
        }
        // An interpolated string whose constant strings Luau put in its
        // text: each hole of the pattern's text either still a hole of the
        // site's, taking its argument, or the string there.
        (RValue::MethodCall(pattern) | RValue::Select(Select::MethodCall(pattern)), RValue::MethodCall(candidate) | RValue::Select(Select::MethodCall(candidate)))
            if let Some(holes) = interpolation_holes(pattern, candidate) =>
        {
            let mut site_arguments = candidate.arguments.iter();
            for (argument, hole) in pattern.arguments.iter().zip(holes) {
                match hole {
                    Some(text) => {
                        if let RValue::Local(param) = argument
                            && ctx.params.contains(param)
                        {
                            b.params.entry(param.clone()).or_insert_with(|| RValue::Literal(Literal::String(text)));
                        }
                    }
                    None => {
                        let Some(site) = site_arguments.next() else { return };
                        seed_unify_value(ctx, argument, site, b);
                    }
                }
            }
        }
        // An interpolated string all of whose holes Luau filled with
        // constant strings: the text alone (`"LastAppliedEnabled"`).
        (RValue::MethodCall(pattern) | RValue::Select(Select::MethodCall(pattern)), RValue::Literal(Literal::String(text))) => {
            let mut escaped = Vec::with_capacity(text.len());
            for &byte in text {
                escaped.push(byte);
                if byte == b'%' {
                    escaped.push(b'%');
                }
            }
            let site = crate::MethodCall::new(RValue::Literal(Literal::String(escaped)), "format".into(), Vec::new());
            if let Some(holes) = interpolation_holes(pattern, &site) {
                for (argument, hole) in pattern.arguments.iter().zip(holes) {
                    if let (RValue::Local(param), Some(text)) = (argument, hole)
                        && ctx.params.contains(param)
                    {
                        b.params.entry(param.clone()).or_insert_with(|| RValue::Literal(Literal::String(text)));
                    }
                }
            }
        }
        // A constructor's fields, key by key (`{ SpawnedBy = reason or
        // "unknown", Last = event }`).
        (RValue::Table(pattern), RValue::Table(candidate)) if pattern.0.len() == candidate.0.len() => {
            for ((pattern_key, pattern_value), (candidate_key, candidate_value)) in pattern.0.iter().zip(&candidate.0) {
                if pattern_key == candidate_key {
                    seed_unify_value(ctx, pattern_value, candidate_value, b);
                }
            }
        }
        // Into the operands of an operation and an index, where one of the
        // above may be (`p[`LastApplied{name}`] == nil`).
        (RValue::Binary(pattern), RValue::Binary(candidate)) if pattern.operation == candidate.operation => {
            seed_unify_value(ctx, &pattern.left, &candidate.left, b);
            seed_unify_value(ctx, &pattern.right, &candidate.right, b);
        }
        (RValue::Unary(pattern), RValue::Unary(candidate)) if pattern.operation == candidate.operation => {
            seed_unify_value(ctx, &pattern.value, &candidate.value, b);
        }
        (RValue::Index(pattern), RValue::Index(candidate)) => {
            seed_unify_value(ctx, &pattern.left, &candidate.left, b);
            seed_unify_value(ctx, &pattern.right, &candidate.right, b);
        }
        _ => {}
    }
}

fn seed_unify_stmt(ctx: &MatchCtx, pattern: &Statement, candidate: &Statement, b: &mut Bindings) {
    match (pattern, candidate) {
        (Statement::Assign(left), Statement::Assign(right)) => {
            if left.prefix != right.prefix || left.parallel != right.parallel {
                return;
            }
            for (pl, cl) in left.left.iter().zip(&right.left) {
                if unify_lvalue(ctx, pl, cl, b).is_err()
                    && let (LValue::Index(pattern), LValue::Index(candidate)) = (pl, cl)
                {
                    seed_unify_value(ctx, &pattern.left, &candidate.left, b);
                    seed_unify_value(ctx, &pattern.right, &candidate.right, b);
                }
            }
            seed_unify_values(ctx, &left.right, &right.right, b);
        }
        (Statement::Call(left), Statement::Call(right)) if left.same_execution(right) => {
            let _ = unify_rvalue(ctx, &left.value, &right.value, b);
            seed_unify_values(ctx, &left.arguments, &right.arguments, b);
        }
        (Statement::MethodCall(left), Statement::MethodCall(right))
            if left.method == right.method =>
        {
            let _ = unify_rvalue(ctx, &left.value, &right.value, b);
            seed_unify_values(ctx, &left.arguments, &right.arguments, b);
        }
        (Statement::If(left), Statement::If(right)) => {
            seed_unify_value(ctx, &left.condition, &right.condition, b);
            seed_unify_block_in(ctx, &left.then_block.lock().0, &right.then_block.lock().0, b);
            seed_unify_block_in(ctx, &left.else_block.lock().0, &right.else_block.lock().0, b);
        }
        (Statement::While(left), Statement::While(right)) => {
            seed_unify_value(ctx, &left.condition, &right.condition, b);
            seed_unify_block_in(ctx, &left.block.lock().0, &right.block.lock().0, b);
        }
        (Statement::Repeat(left), Statement::Repeat(right)) => {
            seed_unify_value(ctx, &left.condition, &right.condition, b);
            seed_unify_block_in(ctx, &left.block.lock().0, &right.block.lock().0, b);
        }
        (Statement::NumericFor(left), Statement::NumericFor(right)) => {
            let _ = unify_rvalue(ctx, &left.initial, &right.initial, b);
            let _ = unify_rvalue(ctx, &left.limit, &right.limit, b);
            let _ = unify_rvalue(ctx, &left.step, &right.step, b);
            let _ = unify_local(ctx, &left.counter, &right.counter, b);
            seed_unify_block_in(ctx, &left.block.lock().0, &right.block.lock().0, b);
        }
        (Statement::GenericFor(left), Statement::GenericFor(right)) => {
            for (pl, cl) in left.res_locals.iter().zip(&right.res_locals) {
                let _ = unify_local(ctx, pl, cl, b);
            }
            seed_unify_values(ctx, &left.right, &right.right, b);
            seed_unify_block_in(ctx, &left.block.lock().0, &right.block.lock().0, b);
        }
        (Statement::Return(left), Statement::Return(right)) => {
            seed_unify_values(ctx, &left.values, &right.values, b);
        }
        // A value the copy stores into its result.
        (Statement::Return(left), Statement::Assign(right)) if !right.prefix && left.values.len() == right.right.len() => {
            seed_unify_values(ctx, &left.values, &right.right, b);
        }
        (Statement::SetList(left), Statement::SetList(right)) => {
            let _ = unify_local(ctx, &left.object_local, &right.object_local, b);
            seed_unify_values(ctx, &left.values, &right.values, b);
            if let (Some(pl), Some(cl)) = (&left.tail, &right.tail) {
                let _ = unify_rvalue(ctx, pl, cl, b);
            }
        }
        _ => {}
    }
}

/// Substitutes `bindings` into `value` and folds what that made constant;
/// whether anything was substituted.
/// The type name `typeof(K)` / `type(K)` gives for a constant `K` the
/// compiler folds: nil, a boolean, a number or a string.
fn type_name_of_constant(call: &Call) -> Option<&'static str> {
    let (RValue::Global(callee), [RValue::Literal(constant)]) = (&*call.value, call.arguments.as_slice()) else { return None };
    if callee.0 != b"typeof" && callee.0 != b"type" {
        return None;
    }
    Some(match constant {
        Literal::Nil => "nil",
        Literal::Boolean(_) => "boolean",
        Literal::Number(_) => "number",
        Literal::String(_) => "string",
        _ => return None,
    })
}

/// `typeof(p) == "string"` (`type`, `~=`, either side): a test a constant
/// argument folds, as a truth test does.
fn type_tested_param(value: &RValue) -> Option<&RcLocal> {
    let RValue::Binary(binary) = value else { return None };
    if !matches!(binary.operation, BinaryOperation::Equal | BinaryOperation::NotEqual) {
        return None;
    }
    fn tested<'a>(call: &'a RValue, name: &RValue) -> Option<&'a RcLocal> {
        match (call, name) {
            (RValue::Call(call) | RValue::Select(Select::Call(call)), RValue::Literal(Literal::String(_))) => match (&*call.value, call.arguments.as_slice()) {
                (RValue::Global(callee), [RValue::Local(param)]) if callee.0 == b"typeof" || callee.0 == b"type" => Some(param),
                _ => None,
            },
            _ => None,
        }
    }
    tested(&binary.left, &binary.right).or_else(|| tested(&binary.right, &binary.left))
}

fn specialize_rvalue(value: &mut RValue, bindings: &FxHashMap<RcLocal, RValue>) -> bool {
    if let RValue::Local(local) = value
        && let Some(replacement) = bindings.get(local)
    {
        *value = replacement.clone();
        return true;
    }
    let mut substituted = false;
    value.visit_rvalues_mut(&mut |child| {
        substituted |= specialize_rvalue(child, bindings);
        true
    });
    let owned = std::mem::replace(value, RValue::Literal(Literal::Nil));
    *value = match owned {
        RValue::Binary(binary)
            if matches!(
                binary.operation,
                BinaryOperation::Equal | BinaryOperation::NotEqual
            ) && matches!(
                (&*binary.left, &*binary.right),
                (RValue::Literal(_), RValue::Literal(_))
            ) =>
        {
            let (RValue::Literal(left), RValue::Literal(right)) = (&*binary.left, &*binary.right)
            else {
                unreachable!()
            };
            if let Some(equal) = runtime_literal_equal(left, right) {
                RValue::Literal(Literal::Boolean(
                    if binary.operation == BinaryOperation::Equal {
                        equal
                    } else {
                        !equal
                    },
                ))
            } else {
                RValue::Binary(binary)
            }
        }
        RValue::Binary(binary)
            if matches!(binary.operation, BinaryOperation::And | BinaryOperation::Or)
                && matches!(&*binary.left, RValue::Literal(_)) =>
        {
            let truthy = specialized_truth(&binary.left).unwrap();
            match binary.operation {
                BinaryOperation::And if truthy => *binary.right,
                BinaryOperation::And => *binary.left,
                BinaryOperation::Or if truthy => *binary.left,
                BinaryOperation::Or => *binary.right,
                _ => unreachable!(),
            }
        }
        // An interpolated string given constant strings, which Luau puts
        // in its text (`"... to {name} ({kind} expected"` with `name` and
        // `kind` constants is `"... to spr.target (Instance expected"`).
        RValue::MethodCall(call) if substituted && let Some(folded) = interpolated_constants(&call) => folded,
        RValue::Select(Select::MethodCall(call)) if substituted && let Some(folded) = interpolated_constants(&call) => match folded {
            RValue::MethodCall(call) => RValue::Select(Select::MethodCall(call)),
            other => other,
        },
        // `X or Y` where a constant made `X` (`true and X`, `X` truthy):
        // `Y` never runs, `X` still does, as in the copy.
        RValue::Binary(binary)
            if substituted && binary.operation == BinaryOperation::Or && crate::select_value::known_truthy(&binary.left) =>
        {
            *binary.left
        }
        // `typeof(p)` / `type(p)` of a constant argument, which Luau folds
        // in the copy (`typeof(nil) == "string"` is `false` there).
        RValue::Call(ref call) | RValue::Select(Select::Call(ref call)) if substituted && let Some(name) = type_name_of_constant(call) => {
            RValue::Literal(Literal::String(name.into()))
        }
        // Arithmetic and comparisons a constant argument made constant, as
        // Luau folded them in the copy (`1 * p` is `3`, `p >= 4` is `false`
        // for `3`, `math.pow(10, p)` is `100` for `2`); the helper's own
        // constant expressions read as written.
        other @ (RValue::Binary(_) | RValue::Unary(_) | RValue::Call(_) | RValue::Select(Select::Call(_)))
            if substituted && let Some(value) = fold::evaluate(&other, &|_| None, &fold::PureHelpers::default()) =>
        {
            RValue::Literal(value.literal())
        }
        other => other.reduce(),
    };
    substituted
}

/// For `pattern` and `candidate`, `format` calls on literal texts of the
/// `%*` form, what each hole of the pattern's text is in the candidate's:
/// `None` still a hole, or the string Luau put there. `None` where the
/// texts do not align.
fn interpolation_holes(pattern: &crate::MethodCall, candidate: &crate::MethodCall) -> Option<Vec<Option<Vec<u8>>>> {
    let (RValue::Literal(Literal::String(text)), RValue::Literal(Literal::String(site))) = (pattern.value.as_ref(), candidate.value.as_ref()) else {
        return None;
    };
    if pattern.method != "format" || candidate.method != "format" {
        return None;
    }
    // The fixed parts between `%*` holes, `%%` kept as written.
    let mut parts: Vec<&[u8]> = Vec::new();
    let (mut start, mut at) = (0, 0);
    while at < text.len() {
        match (text[at], text.get(at + 1)) {
            (b'%', Some(b'*')) => {
                parts.push(&text[start..at]);
                at += 2;
                start = at;
            }
            (b'%', Some(b'%')) => at += 2,
            (b'%', _) => return None,
            _ => at += 1,
        }
    }
    parts.push(&text[start..]);
    if parts.len() != pattern.arguments.len() + 1 || !site.starts_with(parts[0]) {
        return None;
    }
    let mut holes = Vec::with_capacity(pattern.arguments.len());
    let mut cursor = parts[0].len();
    for (index, next) in parts[1..].iter().enumerate() {
        let last = index + 2 == parts.len();
        if site[cursor..].starts_with(b"%*") && (if last { site[cursor + 2..] == **next } else { site[cursor + 2..].starts_with(next) }) {
            holes.push(None);
            cursor += 2 + next.len();
            continue;
        }
        let end = if last {
            site.len().checked_sub(next.len()).filter(|&end| end >= cursor && site[end..] == **next)?
        } else {
            cursor + site[cursor..].windows(next.len().max(1)).position(|window| next.is_empty() || window == *next)?
        };
        let escaped = &site[cursor..end];
        let mut text = Vec::with_capacity(escaped.len());
        let mut index = 0;
        while index < escaped.len() {
            if escaped[index] == b'%' {
                if escaped.get(index + 1) != Some(&b'%') {
                    return None;
                }
                index += 1;
            }
            text.push(escaped[index]);
            index += 1;
        }
        holes.push(Some(text));
        cursor = end + next.len();
    }
    (cursor == site.len()).then_some(holes)
}

/// `("a%*b%*c"):format(x, "k")`, the form of `` `a{x}b{"k"}c` ``, with each
/// string argument in the text where its `%*` is, as Luau's compiler puts
/// constant strings; `None` where no argument is a string or the text has
/// another specifier than `%*` and `%%`.
fn interpolated_constants(call: &crate::MethodCall) -> Option<RValue> {
    let RValue::Literal(Literal::String(text)) = call.value.as_ref() else { return None };
    if call.method != "format" || !call.arguments.iter().any(|argument| matches!(argument, RValue::Literal(Literal::String(_)))) {
        return None;
    }
    let mut folded: Vec<u8> = Vec::with_capacity(text.len());
    let mut arguments = call.arguments.iter();
    let mut kept = Vec::new();
    let mut at = 0;
    while at < text.len() {
        if text[at] != b'%' {
            folded.push(text[at]);
            at += 1;
            continue;
        }
        match text.get(at + 1) {
            Some(b'%') => folded.extend_from_slice(b"%%"),
            Some(b'*') => match arguments.next()? {
                RValue::Literal(Literal::String(constant)) => {
                    for &byte in constant {
                        folded.push(byte);
                        if byte == b'%' {
                            folded.push(b'%');
                        }
                    }
                }
                other => {
                    folded.extend_from_slice(b"%*");
                    kept.push(other.clone());
                }
            },
            _ => return None,
        }
        at += 2;
    }
    if arguments.next().is_some() {
        return None;
    }
    if kept.is_empty() {
        // No `%*` left: the text itself, `%%` read as `%`.
        let mut plain = Vec::with_capacity(folded.len());
        let mut index = 0;
        while index < folded.len() {
            plain.push(folded[index]);
            index += if folded[index] == b'%' { 2 } else { 1 };
        }
        return Some(RValue::Literal(Literal::String(plain)));
    }
    let mut format = call.clone();
    format.value = Box::new(RValue::Literal(Literal::String(folded)));
    format.arguments = kept;
    Some(RValue::MethodCall(format))
}

fn runtime_literal_equal(left: &Literal, right: &Literal) -> Option<bool> {
    match (left, right) {
        (Literal::Number(left), Literal::Number(right)) => Some(left == right),
        (Literal::Nil, Literal::Nil) => Some(true),
        (Literal::Boolean(left), Literal::Boolean(right)) => Some(left == right),
        (Literal::String(left), Literal::String(right)) => Some(left == right),
        // Keep vector/other literal kinds out of the partial evaluator: their
        // runtime equality representation is VM-specific, while cross-kind Lua
        // primitives are always unequal.
        (left, right) if std::mem::discriminant(left) != std::mem::discriminant(right) => {
            Some(false)
        }
        _ => None,
    }
}

fn specialized_truth(value: &RValue) -> Option<bool> {
    match value {
        RValue::Literal(Literal::Nil) => Some(false),
        RValue::Literal(Literal::Boolean(value)) => Some(*value),
        RValue::Literal(_) => Some(true),
        _ => None,
    }
}

fn specialize_block(stmts: &mut Vec<Statement>, bindings: &FxHashMap<RcLocal, RValue>) {
    let mut output = Vec::with_capacity(stmts.len());
    for mut statement in std::mem::take(stmts) {
        // A condition a constant reached reads only its truth: `not (false
        // or not v)` is `v` there, as the copy's canon spells it.
        let condition = match &mut statement {
            Statement::If(node) => Some(&mut node.condition),
            Statement::While(node) => Some(&mut node.condition),
            Statement::Repeat(node) => Some(&mut node.condition),
            _ => None,
        };
        match condition {
            Some(condition) => {
                if specialize_rvalue(condition, bindings) {
                    *condition = std::mem::replace(condition, RValue::Literal(Literal::Nil)).reduce_condition();
                }
            }
            None => {
                statement.visit_rvalues_mut(&mut |value| {
                    specialize_rvalue(value, bindings);
                    true
                });
            }
        }

        match &mut statement {
            Statement::If(node) => {
                specialize_block(&mut node.then_block.lock().0, bindings);
                specialize_block(&mut node.else_block.lock().0, bindings);
                if let Some(take_then) = specialized_truth(&node.condition) {
                    let selected = if take_then {
                        std::mem::take(&mut node.then_block.lock().0)
                    } else {
                        std::mem::take(&mut node.else_block.lock().0)
                    };
                    output.extend(selected);
                    if sequence_has_terminal_tail(&output) {
                        break;
                    }
                    continue;
                }
            }
            Statement::While(node) => specialize_block(&mut node.block.lock().0, bindings),
            Statement::Repeat(node) => specialize_block(&mut node.block.lock().0, bindings),
            Statement::NumericFor(node) => specialize_block(&mut node.block.lock().0, bindings),
            Statement::GenericFor(node) => specialize_block(&mut node.block.lock().0, bindings),
            _ => {}
        }

        let terminal = matches!(
            statement,
            Statement::Return(_) | Statement::Break(_) | Statement::Continue(_)
        );
        output.push(statement);
        if terminal {
            break;
        }
    }
    *stmts = output;
}

fn sequence_has_terminal_tail(stmts: &[Statement]) -> bool {
    stmts
        .iter()
        .rev()
        .find(|statement| !matches!(statement, Statement::Empty(_) | Statement::Comment(_)))
        .is_some_and(|statement| match statement {
            Statement::Return(_) | Statement::Break(_) | Statement::Continue(_) => true,
            Statement::If(node) => {
                sequence_has_terminal_tail(&node.then_block.lock().0)
                    && sequence_has_terminal_tail(&node.else_block.lock().0)
            }
            _ => false,
        })
}

/// CPS loop-return refolding copies a caller continuation into a callee loop.
/// Only `return` has the same target at both locations; `break`/`continue` are
/// lexically bound to different loops and cannot be compared structurally.
/// Whether the window ends (in its last statement, or an arm of a final `if`
/// at any depth) with a copy of the canonical `continuation` that then falls
/// through, so that the copy and the real continuation both run. A copy the
/// inliner makes ends by leaving the function, which the window's canonical
/// form drops at its end; the raw window still shows it.
fn tail_copy_falls_through(window: &[Statement], continuation: &[Statement]) -> bool {
    if continuation.is_empty() {
        // The continuation is a bare `return`: falling into it is returning.
        return false;
    }
    let ends_with_copy = |block: &[Statement]| {
        let canonical = canon(block);
        canonical.len() >= continuation.len()
            && crate::factor_common_tails::block_alpha_eq(
                &canonical[canonical.len() - continuation.len()..],
                continuation,
            )
    };
    if !sequence_has_return_tail(window) && ends_with_copy(window) {
        return true;
    }
    match window.iter().rev().find(|s| !matches!(s, Statement::Empty(_) | Statement::Comment(_))) {
        Some(Statement::If(branch)) => {
            tail_copy_falls_through(&branch.then_block.lock().0, continuation)
                || tail_copy_falls_through(&branch.else_block.lock().0, continuation)
        }
        _ => false,
    }
}

fn sequence_has_return_tail(stmts: &[Statement]) -> bool {
    stmts
        .iter()
        .rev()
        .find(|statement| !matches!(statement, Statement::Empty(_) | Statement::Comment(_)))
        .is_some_and(|statement| match statement {
            Statement::Return(_) => true,
            Statement::If(node) => {
                sequence_has_return_tail(&node.then_block.lock().0)
                    && sequence_has_return_tail(&node.else_block.lock().0)
            }
            _ => false,
        })
}

fn has_depth_zero_loop_control(stmts: &[Statement], loop_depth: usize) -> bool {
    // Once inside another loop, every break/continue belongs to that loop
    // (or a deeper one). No descendant can transfer to the original loop.
    if loop_depth != 0 { return false; }
    stmts.iter().any(|statement| match statement {
        Statement::Break(_) | Statement::Continue(_) => true,
        Statement::If(node) => {
            has_depth_zero_loop_control(&node.then_block.lock().0, loop_depth)
                || has_depth_zero_loop_control(&node.else_block.lock().0, loop_depth)
        }
        _ => false,
    })
}

/// Compose the statements executed after a site in the current block with the
/// continuation inherited from enclosing `if` arms.  The outer segment is
/// unreachable when the local segment definitely transfers control.
fn continuation_segments<'a>(local: &'a [Statement], outer: &[&'a [Statement]]) -> Vec<&'a [Statement]> {
    let mut result = Vec::with_capacity(outer.len() + 1);
    if !local.is_empty() { result.push(local); }
    if !sequence_has_terminal_tail(local) { result.extend_from_slice(outer); }
    result
}

fn semantic_continuation(local: &[Statement], outer: &[&[Statement]]) -> Vec<Statement> {
    continuation_segments(local, outer).into_iter().flat_map(|segment| segment.iter().cloned()).collect()
}

/// `stmts[i]` is an init-less `local R` declaration -> returns R.
fn result_decl(s: &Statement) -> Option<RcLocal> {
    if let Statement::Assign(a) = s {
        if a.prefix && !a.parallel && a.left.len() == 1 {
            if let LValue::Local(r) = &a.left[0] {
                if a.right.is_empty()
                    || (a.right.len() == 1 && matches!(a.right[0], RValue::Literal(Literal::Nil)))
                {
                    return Some(r.clone());
                }
            }
        }
    }
    None
}

fn block_reads_local(stmts: &[Statement], target: &RcLocal) -> bool {
    local_queries::reads(stmts, target)
}

fn args_vec_eq(a: &[RValue], b: &[RValue]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| rvalue_exact_eq(x, y))
}

fn branch_conditions_read_any(stmts: &[Statement], params: &FxHashSet<RcLocal>) -> bool {
    stmts.iter().any(|statement| match statement {
        Statement::If(node) => {
            node.condition
                .values_read()
                .into_iter()
                .any(|local| params.contains(local))
                || branch_conditions_read_any(&node.then_block.lock().0, params)
                || branch_conditions_read_any(&node.else_block.lock().0, params)
        }
        Statement::While(node) => branch_conditions_read_any(&node.block.lock().0, params),
        Statement::Repeat(node) => branch_conditions_read_any(&node.block.lock().0, params),
        Statement::NumericFor(node) => branch_conditions_read_any(&node.block.lock().0, params),
        Statement::GenericFor(node) => branch_conditions_read_any(&node.block.lock().0, params),
        _ => false,
    })
}

/// A helper's `return` from inside a loop, inlined where code follows the
/// call, becomes a flag and a `break`: `local ok = true; for … do if c then
/// ok = false; break end end; if ok then REST end`. Gives back the helper's
/// `for … do if c then return end end; REST` where that ends `window` (or
/// an arm of its last `if`, at any depth): a `return` skips everything after
/// it, the flag only REST. Every `break` of that loop must clear the flag,
/// which nothing else reads or writes. Also returns the flags, which the
/// rebuilt call no longer declares.
fn unflag_loop_exits(window: &[Statement]) -> Option<(Vec<Statement>, FxHashSet<RcLocal>)> {
    let mut flags = FxHashSet::default();
    let block = unflag_block(window, &mut flags)?;
    Some((block, flags))
}

fn unflag_block(block: &[Statement], flags: &mut FxHashSet<RcLocal>) -> Option<Vec<Statement>> {
    let real: Vec<usize> = (0..block.len()).filter(|&k| !is_match_trivia(&block[k])).collect();
    if let [.., declaration, looped, guarded] = real[..]
        && let Statement::Assign(assign) = &block[declaration]
        && assign.prefix
        && let ([LValue::Local(flag)], [RValue::Literal(Literal::Boolean(true))]) =
            (assign.left.as_slice(), assign.right.as_slice())
        && let Statement::If(guard) = &block[guarded]
        && matches!(&guard.condition, RValue::Local(read) if read == flag)
        && guard.else_block.lock().0.is_empty()
        && count_local_reads(&guard.then_block.lock().0, flag) == 0
        && !block_writes_local(&guard.then_block.lock().0, flag)
        && let Some(exits) = return_from_loop(&block[looped], flag, None)
    {
        flags.insert(flag.clone());
        let mut out: Vec<Statement> = block[..declaration].to_vec();
        out.extend(block[declaration + 1..looped].iter().cloned());
        out.push(exits);
        out.extend(guard.then_block.lock().0.iter().cloned());
        return Some(out);
    }
    let &last = real.last()?;
    let Statement::If(branch) = &block[last] else { return None };
    let then_block = unflag_block(&branch.then_block.lock().0, flags);
    let else_block = unflag_block(&branch.else_block.lock().0, flags);
    if then_block.is_none() && else_block.is_none() {
        return None;
    }
    let rebuilt = If::new(
        branch.condition.clone(),
        Block(then_block.unwrap_or_else(|| branch.then_block.lock().0.clone())),
        Block(else_block.unwrap_or_else(|| branch.else_block.lock().0.clone())),
    );
    let mut out = block.to_vec();
    out[last] = rebuilt.into();
    Some(out)
}

/// `looped` with each `flag = false; break` of its own turned into `return`,
/// when those are its only `break`s and its only uses of `flag`. With a
/// `result`, each exit is `result = x; flag = false; break`, turned into
/// `return x`.
fn return_from_loop(looped: &Statement, flag: &RcLocal, result: Option<&RcLocal>) -> Option<Statement> {
    fn exits(stmts: &[Statement], flag: &RcLocal, result: Option<&RcLocal>, replaced: &mut usize) -> Option<Vec<Statement>> {
        let clears_flag = |statement: &Statement| matches!(statement, Statement::Assign(assign)
            if !assign.prefix
                && matches!(assign.left.as_slice(), [LValue::Local(written)] if written == flag)
                && matches!(assign.right.as_slice(), [RValue::Literal(Literal::Boolean(false))]));
        let next_real = |from: usize| (from..stmts.len()).find(|&n| !is_match_trivia(&stmts[n]));
        let mut out = Vec::with_capacity(stmts.len());
        let mut k = 0;
        while k < stmts.len() {
            let statement = &stmts[k];
            // A value exit: the store, then the flag, then the `break`.
            if let Some(result) = result
                && let Statement::Assign(store) = statement
                && is_plain_local_write(store, result)
                && let Some(clear) = next_real(k + 1)
                && clears_flag(&stmts[clear])
            {
                let next = next_real(clear + 1)?;
                if !matches!(stmts[next], Statement::Break(_)) || reads_local(&store.right[0], flag) {
                    return None;
                }
                out.push(Return::new(vec![store.right[0].clone()]).into());
                *replaced += 1;
                k = next + 1;
                continue;
            }
            if clears_flag(statement) {
                let next = next_real(k + 1)?;
                // A value exit stores its result first.
                if result.is_some() || !matches!(stmts[next], Statement::Break(_)) {
                    return None;
                }
                out.push(Return::new(Vec::new()).into());
                *replaced += 1;
                k = next + 1;
                continue;
            }
            match statement {
                Statement::Break(_) => return None,
                Statement::If(branch) => {
                    if reads_local(&branch.condition, flag) {
                        return None;
                    }
                    let then_block = exits(&branch.then_block.lock().0, flag, result, replaced)?;
                    let else_block = exits(&branch.else_block.lock().0, flag, result, replaced)?;
                    out.push(If::new(branch.condition.clone(), Block(then_block), Block(else_block)).into());
                }
                // A nested loop's `break`s are its own; it may not touch the flag.
                other => {
                    let single = std::slice::from_ref(other);
                    if count_local_reads(single, flag) > 0 || block_writes_local(single, flag) {
                        return None;
                    }
                    out.push(other.clone());
                }
            }
            k += 1;
        }
        Some(out)
    }
    let mut replaced = 0;
    let rebuilt: Statement = match looped {
        Statement::GenericFor(node) => {
            if node.right.iter().any(|value| reads_local(value, flag)) {
                return None;
            }
            let body = exits(&node.block.lock().0, flag, result, &mut replaced)?;
            Statement::GenericFor(GenericFor {
                res_locals: node.res_locals.clone(),
                right: node.right.clone(),
                block: Arc::new(Mutex::new(Block(body))),
                origin: node.origin.clone(),
            })
        }
        Statement::NumericFor(node) => {
            if [&node.initial, &node.limit, &node.step].into_iter().any(|value| reads_local(value, flag)) {
                return None;
            }
            let body = exits(&node.block.lock().0, flag, result, &mut replaced)?;
            Statement::NumericFor(Box::new(NumericFor {
                block: Arc::new(Mutex::new(Block(body))),
                initial: node.initial.clone(),
                limit: node.limit.clone(),
                step: node.step.clone(),
                counter: node.counter.clone(),
            }))
        }
        Statement::While(node) => {
            if reads_local(&node.condition, flag) {
                return None;
            }
            let body = exits(&node.block.lock().0, flag, result, &mut replaced)?;
            While::new(node.condition.clone(), Block(body)).into()
        }
        _ => return None,
    };
    (replaced > 0).then_some(rebuilt)
}

/// A value helper's `return x` from inside a loop, inlined into `local r =
/// f(args)`: Luau stores `x` into `r` and jumps past the rest of the helper,
/// which the structurer writes as a flag and a `break`: `PRE; local r; local
/// ok = true; for … do if c then r = x; ok = false; break end end; if ok then
/// REST end`. The helper's own `return nil` after the loop leaves no store
/// (the declaration already holds `nil`), so the flag's `if` may be missing.
/// Gives back `PRE; for … do if c then return x end end; REST` with `r = nil`
/// closing a REST that never stores `r`: the helper's body with its returns
/// after the loop as stores to `r`, the shape a value pattern unifies
/// against. A `return` skips the rest of the helper, the flag only REST, so
/// every `break` of the loop must store `r` and clear the flag, which nothing
/// else reads or writes, and the loop may not write `r` otherwise.
fn unflag_value_loop(
    pre: &[Statement],
    looped: &Statement,
    guard: Option<&Statement>,
    result: &RcLocal,
    flag: &RcLocal,
) -> Option<Vec<Statement>> {
    let exits = return_from_loop(looped, flag, Some(result))?;
    if block_writes_local(std::slice::from_ref(&exits), result) {
        return None;
    }
    let mut rest = Vec::new();
    if let Some(guard) = guard {
        let Statement::If(guard) = guard else { return None };
        let then_block = guard.then_block.lock();
        if !guard.else_block.lock().0.is_empty()
            || count_local_reads(&then_block.0, flag) > 0
            || block_writes_local(&then_block.0, flag)
        {
            return None;
        }
        rest.extend(then_block.0.iter().cloned());
    }
    if !block_writes_local(&rest, result) {
        rest.push(Assign::new(vec![LValue::Local(result.clone())], vec![RValue::Literal(Literal::Nil)]).into());
    }
    let mut window = Vec::with_capacity(pre.len() + 1 + rest.len());
    window.extend(pre.iter().cloned());
    window.push(exits);
    window.extend(rest);
    Some(window)
}

fn reads_local(value: &RValue, local: &RcLocal) -> bool {
    local_queries::value_reads(value, local)
}

fn block_writes_local(stmts: &[Statement], local: &RcLocal) -> bool {
    local_queries::writes(stmts, local)
}

fn is_void_return_guard(statement: &Statement) -> bool {
    let Statement::If(node) = statement else {
        return false;
    };
    node.else_block.lock().0.is_empty()
        && matches!(node.then_block.lock().0.last(), Some(Statement::Return(ret)) if ret.values.is_empty())
}

fn has_loop_void_return(stmts: &[Statement], inside_loop: bool) -> bool {
    stmts.iter().any(|statement| {
        (inside_loop && is_void_return_guard(statement))
            || match statement {
                Statement::If(node) => {
                    has_loop_void_return(&node.then_block.lock().0, inside_loop)
                        || has_loop_void_return(&node.else_block.lock().0, inside_loop)
                }
                Statement::While(node) => has_loop_void_return(&node.block.lock().0, true),
                Statement::Repeat(node) => has_loop_void_return(&node.block.lock().0, true),
                Statement::NumericFor(node) => has_loop_void_return(&node.block.lock().0, true),
                Statement::GenericFor(node) => has_loop_void_return(&node.block.lock().0, true),
                _ => false,
            }
    })
}

// ===================================================================
// Target collection + per-function gates
// ===================================================================

/// Whether some `local f = function ... end` passes the gates of
/// [`collect_targets`] that depend only on the helper itself (a necessary
/// condition for any target).
fn any_structural_target(body: &Block, copies: Option<&evidence::Copies>) -> bool {
    let mut found = false;
    each_closure_decl(&body.0, &mut |_, function| {
        if found {
            return;
        }
        let g = function.lock();
        if g.is_variadic || body_unsafe(&g.body.0) {
            return;
        }
        let (body, _) = pattern_body(&g.body.0, &g.parameters);
        let Some((kind, falls_off)) = classify_returns(&body) else { return; };
        let pattern = if falls_off { canon(&returning_nil(&body)) } else { canon(&body) };
        if pattern.is_empty() {
            return;
        }
        let loop_exit = kind == TKind::Value && !value_leaf_shape(&pattern)
            && (loop_return_split(&pattern).is_some() || loop_exit_shape(&pattern));
        // Below the floor only where line info shows copies (E1).
        if anchor_score(&pattern, &g.parameters) + LOOP_EXIT_ANCHORS * usize::from(loop_exit) < 2
            && !g.bytecode_proto_id.is_some_and(|proto| copies.is_some_and(|copies| copies.inlined_anywhere(proto)))
        {
            return;
        }
        found = match kind {
            TKind::Void => !block_has_return(&pattern)
                || has_loop_void_return(&pattern, false),
            TKind::Value => value_leaf_shape(&pattern) || loop_exit,
        };
    });
    found
}

/// The part of a helper's body its sites repeat, and the locals it returns
/// in place of a call's results ([`local_tuple_return`],
/// [`branch_tuple_return`]; usually none).
fn pattern_body<'a>(body: &'a [Statement], parameters: &[RcLocal]) -> (std::borrow::Cow<'a, [Statement]>, Vec<RcLocal>) {
    if let Some((rest, returned)) = local_tuple_return(body, parameters) {
        return (std::borrow::Cow::Borrowed(rest), returned);
    }
    if let Some((lowered, returned)) = branch_tuple_return(body, parameters) {
        return (std::borrow::Cow::Owned(lowered), returned);
    }
    if let Some((lowered, returned)) = straight_tuple_return(body, parameters) {
        return (std::borrow::Cow::Owned(lowered), returned);
    }
    if let Some(lowered) = return_from_tail_loop(body).filter(|_| !value_leaf_shape(&canon(body))) {
        return (std::borrow::Cow::Owned(lowered), Vec::new());
    }
    if let Some(lowered) = returned_local_leaves(body) {
        return (std::borrow::Cow::Owned(lowered), Vec::new());
    }
    if let Some(lowered) = distributed_tail(body) {
        return (std::borrow::Cow::Owned(lowered), Vec::new());
    }
    (std::borrow::Cow::Borrowed(body), Vec::new())
}

/// The statements after an `if` that returns on some path and falls off
/// its end on others, returning on every path themselves: they run at each
/// of those ends, so each takes a copy (`if t then local v = t[k]; if ok(v)
/// then return v end end; if typeof(d) == "string" then return d end;
/// return ""`). The copy Luau inlined reaches them from each end too, and
/// a constant argument folds them to a store there. Only a tail small
/// enough to repeat, and only where that makes every return a leaf.
fn distributed_tail(body: &[Statement]) -> Option<Vec<Statement>> {
    const MAX_TAIL_NODES: usize = 64;
    if value_leaf_shape(&canon(body)) {
        return None;
    }
    let at = body.iter().rposition(|statement| matches!(statement, Statement::If(f) if is_distributing_if(f)))?;
    let (head, rest) = body.split_at(at);
    let (branch, tail) = rest.split_first()?;
    let real = tail.iter().filter(|statement| !is_match_trivia(statement)).count();
    if real < 2
        || open_ends(tail) != Some(0)
        || block_has_return(head)
        || tail.iter().map(dbg_stmt_node_count).sum::<usize>() > MAX_TAIL_NODES
    {
        return None;
    }
    let mut out = head.to_vec();
    out.extend(graft_all(vec![branch.clone()], tail));
    value_leaf_shape(&canon(&out)).then_some(out)
}

/// `local R; if ... then ...; R = X else ...; R = Y end; return R` ending a
/// helper, `R` stored last on every path of the `if` and read nowhere else:
/// those stores are its returns (`if ... then ...; return X else ...;
/// return Y end`), the shape its copies take, storing each leaf into their
/// result, declared there or a local the caller has (`local v =
/// IsFinite(x)`, then `v = IsFinite(y)` in an `and` chain).
fn returned_local_leaves(body: &[Statement]) -> Option<Vec<Statement>> {
    fn returning(stmts: &[Statement], result: &RcLocal) -> Option<Vec<Statement>> {
        let (last, rest) = stmts.split_last()?;
        let mut written = FxHashSet::default();
        collect_written(rest, &mut written);
        if written.contains(result) || block_reads_local(rest, result) {
            return None;
        }
        let leaf: Statement = match last {
            Statement::Assign(store)
                if !store.prefix
                    && !store.parallel
                    && !store.compound
                    && store.left.len() == 1
                    && store.right.len() == 1
                    && store.left[0].as_local() == Some(result)
                    && !reads_local(&store.right[0], result) =>
            {
                Return::new(vec![store.right[0].clone()]).into()
            }
            Statement::If(branch) if !reads_local(&branch.condition, result) => If::new(
                branch.condition.clone(),
                Block(returning(&branch.then_block.lock().0, result)?),
                Block(returning(&branch.else_block.lock().0, result)?),
            )
            .into(),
            _ => return None,
        };
        let mut out = rest.to_vec();
        out.push(leaf);
        Some(out)
    }
    let [prefix @ .., Statement::Assign(declaration), branch @ Statement::If(_), Statement::Return(ret)] = body else { return None };
    let (true, [LValue::Local(result)], []) = (declaration.prefix, declaration.left.as_slice(), declaration.right.as_slice()) else {
        return None;
    };
    if !matches!(ret.values.as_slice(), [RValue::Local(returned)] if returned == result)
        || closures_capture_any(std::slice::from_ref(branch), std::slice::from_ref(result))
    {
        return None;
    }
    let mut out = prefix.to_vec();
    out.extend(returning(std::slice::from_ref(branch), result)?);
    Some(out)
}

/// `while true do ... break ... end; return t` ending a helper: each `break`
/// of the loop leads straight to the `return`, so the loop may return there
/// (`if found then return i end`), the shape [`loop_exit_shape`] admits.
fn return_from_tail_loop(body: &[Statement]) -> Option<Vec<Statement>> {
    fn owns_break(stmts: &[Statement]) -> bool {
        stmts.iter().any(|statement| match statement {
            Statement::Break(_) => true,
            Statement::If(branch) => owns_break(&branch.then_block.lock().0) || owns_break(&branch.else_block.lock().0),
            _ => false,
        })
    }
    fn returning(stmts: &[Statement], ret: &Return) -> Vec<Statement> {
        stmts.iter().map(|statement| match statement {
            Statement::Break(_) => Statement::Return(ret.clone()),
            Statement::If(branch) => If::new(
                branch.condition.clone(),
                Block(returning(&branch.then_block.lock().0, ret)),
                Block(returning(&branch.else_block.lock().0, ret)),
            ).into(),
            other => other.clone(),
        }).collect()
    }
    let (Statement::Return(ret), rest) = body.split_last()? else { return None };
    let (Statement::While(node), prefix) = rest.split_last()? else { return None };
    let looped = node.block.lock();
    if !matches!(node.condition, RValue::Literal(Literal::Boolean(true)))
        || !matches!(ret.values.as_slice(), [value] if is_truncatable_return_value(value))
        || !owns_break(&looped.0)
    {
        return None;
    }
    let mut out = prefix.to_vec();
    out.push(While::new(node.condition.clone(), Block(returning(&looped.0, ret))).into());
    Some(out)
}

/// A value helper whose every `return` ends it, on each path: a leaf, as
/// in [`value_leaf_shape`], or a loop returning from inside, then what its
/// normal exit runs (nothing after a `while true` it leaves only by
/// returning). Its copies store the value and leave the loop by a `break`,
/// past the rest under a flag where there is a rest ([`exit_result_loops`]).
fn loop_exit_shape(stmts: &[Statement]) -> bool {
    if let Some(at) = stmts.iter().position(|statement| loop_body(statement).is_some() && statement_has_return(statement)) {
        let looped = loop_body(&stmts[at]).expect("a loop");
        let mut found = false;
        if block_has_return(&stmts[..at]) || !exits_once(&looped.lock().0, &mut found) || !found {
            return false;
        }
        let rest = &stmts[at + 1..];
        return if rest.iter().all(is_match_trivia) {
            matches!(&stmts[at], Statement::While(node) if matches!(node.condition, RValue::Literal(Literal::Boolean(true))))
                && !has_owned_break(&looped.lock().0)
        } else {
            loop_exit_shape(rest)
        };
    }
    let Some((last, prefix)) = stmts.split_last() else { return false };
    if block_has_return(prefix) {
        return false;
    }
    match last {
        Statement::Return(ret) => matches!(ret.values.as_slice(), [value] if is_truncatable_return_value(value)),
        Statement::If(branch) => {
            let else_block = branch.else_block.lock();
            !else_block.0.is_empty() && loop_exit_shape(&else_block.0) && loop_exit_shape(&branch.then_block.lock().0)
        }
        _ => false,
    }
}

fn loop_body(statement: &Statement) -> Option<&Arc<Mutex<Block>>> {
    match statement {
        Statement::While(node) => Some(&node.block),
        Statement::Repeat(node) => Some(&node.block),
        Statement::NumericFor(node) => Some(&node.block),
        Statement::GenericFor(node) => Some(&node.block),
        _ => None,
    }
}

fn has_owned_break(stmts: &[Statement]) -> bool {
    stmts.iter().any(|statement| match statement {
        Statement::Break(_) => true,
        Statement::If(branch) => has_owned_break(&branch.then_block.lock().0) || has_owned_break(&branch.else_block.lock().0),
        _ => false,
    })
}

/// Every `return` of `stmts` gives one value, none inside a nested loop.
fn exits_once(stmts: &[Statement], found: &mut bool) -> bool {
    stmts.iter().all(|statement| match statement {
        Statement::Return(ret) => {
            *found = true;
            ret.values.len() == 1 && is_truncatable_return_value(&ret.values[0])
        }
        Statement::If(branch) => {
            exits_once(&branch.then_block.lock().0, found) && exits_once(&branch.else_block.lock().0, found)
        }
        // A `return` two loops deep leaves through two flags.
        other => !statement_has_return(other),
    })
}

/// A copy of a [`loop_exit_shape`] helper storing into `result`, unified
/// with its loops' exits given back as returns ([`exit_result_loops`]):
/// plainly, then with a loop's opening exit as its test.
fn unify_loop_exits(t: &Target, region: &[Statement], result: &RcLocal, seed: Bindings, current_func: Option<FnPtr>) -> Option<Unified> {
    if t.loop_exit_at.is_some() || value_leaf_shape(&t.pat) || !loop_exit_shape(&t.pat) {
        return None;
    }
    [false, true].into_iter().find_map(|tested| {
        let window = exit_result_loops(region, result, tested)?;
        if canon_top_len(&window, true) != t.pat.len() || !charge_window(t, &window) || !charge_unify(t, &window) {
            return None;
        }
        let seed = Bindings { loop_exits: true, result: Some(result.clone()), ..seed.clone() };
        try_unify_seeded(t, &canon_recurse(canon_top(&window, true), true), current_func, seed)
            .filter(|unified| unified.result.as_ref() == Some(result))
    })
}

/// A copy of a [`loop_exit_shape`] helper after its result declaration,
/// given back with the helper's returns: in each `while true` loop ending a
/// path of `region`, `r = x; break` is `return x`. Every break of such a loop
/// must store `r` right before it, and the loop may not read or otherwise
/// write `r`. With `tested`, a loop opening with `if c then return x end`
/// is `while not c do ... end; return x`, the form of the helper's `while`
/// whose exit the copy stores before its `break`.
fn exit_result_loops(region: &[Statement], r: &RcLocal, tested: bool) -> Option<Vec<Statement>> {
    fn store(statement: &Statement, r: &RcLocal) -> Option<RValue> {
        let Statement::Assign(assign) = statement else { return None };
        (is_plain_local_write(assign, r) && !assign.compound).then(|| assign.right[0].clone())
    }
    fn exits(stmts: &[Statement], r: &RcLocal) -> Option<Vec<Statement>> {
        let mut out = Vec::with_capacity(stmts.len());
        let mut index = 0;
        while index < stmts.len() {
            match &stmts[index] {
                Statement::Break(_) => return None,
                Statement::If(branch) => out.push(If::new(
                    branch.condition.clone(),
                    Block(exits(&branch.then_block.lock().0, r)?),
                    Block(exits(&branch.else_block.lock().0, r)?),
                ).into()),
                statement => match (store(statement, r), stmts.get(index + 1)) {
                    (Some(value), Some(Statement::Break(_))) => {
                        out.push(Return::new(vec![value]).into());
                        index += 1;
                    }
                    _ => out.push(statement.clone()),
                },
            }
            index += 1;
        }
        Some(out)
    }
    /// `local ok = true; LOOP; if ok then REST end` ending a path
    /// ([`unflag_value_loop`]).
    fn flagged(stmts: &[Statement], r: &RcLocal) -> Option<Vec<Statement>> {
        let real = (0..stmts.len()).filter(|&n| !is_match_trivia(&stmts[n])).collect::<Vec<_>>();
        let (decl, looped, guard) = match real[..] {
            [.., decl, looped, guard] if loop_body(&stmts[looped]).is_some() => (decl, looped, Some(guard)),
            [.., decl, looped] if loop_body(&stmts[looped]).is_some() => (decl, looped, None),
            _ => return None,
        };
        let flag = flag_decl(&stmts[decl])?;
        if guard.is_some_and(|guard| !matches!(&stmts[guard], Statement::If(branch)
            if matches!(&branch.condition, RValue::Local(read) if *read == flag)))
        {
            return None;
        }
        unflag_value_loop(&stmts[..decl], &stmts[looped], guard.map(|guard| &stmts[guard]), r, &flag)
    }
    /// `if c then return x end` opening a loop body: its test and exit.
    fn opening_exit(stmts: &[Statement]) -> Option<(usize, RValue, Return)> {
        let at = stmts.iter().position(|statement| !is_match_trivia(statement))?;
        let Statement::If(branch) = &stmts[at] else { return None };
        if !branch.else_block.lock().0.is_empty() {
            return None;
        }
        let then = branch.then_block.lock();
        let mut real = then.0.iter().filter(|statement| !is_match_trivia(statement));
        let (Some(Statement::Return(ret)), None) = (real.next(), real.next()) else { return None };
        Some((at, branch.condition.clone(), ret.clone()))
    }
    fn ending(stmts: &[Statement], r: &RcLocal, tested: bool, converted: &mut bool) -> Option<Vec<Statement>> {
        if let Some(window) = flagged(stmts, r) {
            *converted = true;
            return Some(window);
        }
        let mut out = stmts.to_vec();
        let at = out.iter().rposition(|statement| !is_match_trivia(statement))?;
        let mut tail = None;
        let replaced: Statement = match &out[at] {
            Statement::If(branch) => {
                // Each guard ends with its `let`: an arm left as it is locks again.
                let then_block = ending(&branch.then_block.lock().0, r, tested, converted);
                let else_block = ending(&branch.else_block.lock().0, r, tested, converted);
                If::new(
                    branch.condition.clone(),
                    Block(then_block.unwrap_or_else(|| branch.then_block.lock().0.clone())),
                    Block(else_block.unwrap_or_else(|| branch.else_block.lock().0.clone())),
                ).into()
            }
            Statement::While(node) if matches!(node.condition, RValue::Literal(Literal::Boolean(true))) => {
                let mut looped = exits(&node.block.lock().0, r)?;
                if block_writes_local(&looped, r) || block_reads_local(&looped, r) {
                    return None;
                }
                *converted = true;
                match opening_exit(&looped).filter(|_| tested) {
                    Some((exit_at, condition, ret)) => {
                        looped.remove(exit_at);
                        tail = Some(Statement::from(ret));
                        While::new(negate_canon(condition), Block(looped)).into()
                    }
                    None => While::new(node.condition.clone(), Block(looped)).into(),
                }
            }
            _ => return Some(out),
        };
        out[at] = replaced;
        out.extend(tail);
        Some(out)
    }
    let mut converted = false;
    let window = ending(region, r, tested, &mut converted)?;
    converted.then_some(window)
}

/// A helper ending with one `return e1, e2, ...` of two or more values, not
/// all its own locals ([`local_tuple_return`] takes those):
/// `local unit = cross.Unit; return unit, v:Cross(unit).Unit`. Luau inlines
/// `local a, b = f(x)` as the body with the values evaluated into the
/// caller's locals in order (`compileExprListTemp`): a value that is a local
/// of the body's top level shares its result's register, another one is
/// declared into a fresh result right there. Returns the body with those
/// declarations in place of the `return`, and the results in order. A local
/// result must be returned once and captured by no closure; a value before
/// the last is cut to one, and the last must be one.
fn straight_tuple_return(body: &[Statement], parameters: &[RcLocal]) -> Option<(Vec<Statement>, Vec<RcLocal>)> {
    let (Statement::Return(ret), rest) = body.split_last()? else { return None };
    let (last, before) = ret.values.split_last()?;
    // The last value gives one result: not a call, unless cut to one or a
    // rebuilt call of a helper returning one (`return look,
    // horizontalUnit(v)` once that copy is a call again).
    let one = is_scalar_return_value(last)
        || matches!(last, RValue::Select(Select::Call(_) | Select::MethodCall(_)))
        || matches!(last, RValue::Call(call) if call.one_result);
    if before.is_empty() || block_has_return(rest) || !before.iter().all(is_truncatable_return_value) || !one {
        return None;
    }
    let declared = |local: &RcLocal| {
        !parameters.contains(local)
            && rest.iter().any(|statement| {
                matches!(statement, Statement::Assign(a)
                    if a.prefix && a.left.iter().any(|l| matches!(l, LValue::Local(x) if x == local)))
            })
    };
    let mut lowered = rest.to_vec();
    let mut results: Vec<RcLocal> = Vec::with_capacity(ret.values.len());
    for value in &ret.values {
        // A shared result is never stored into, so later values may read it.
        let own = match value {
            RValue::Local(local)
                if declared(local) && !results.contains(local) && !closures_capture_any(rest, std::slice::from_ref(local)) =>
            {
                Some(local.clone())
            }
            _ => None,
        };
        match own {
            Some(local) => results.push(local),
            None => {
                let result = RcLocal::default();
                let mut declaration = Assign::new(vec![LValue::Local(result.clone())], vec![value.clone()]);
                declaration.prefix = true;
                lowered.push(declaration.into());
                results.push(result);
            }
        }
    }
    // All of them the body's own locals: `local_tuple_return`'s shape.
    (lowered.len() > rest.len()).then_some((lowered, results))
}

/// A helper returning the same number (two or more) of values on every path,
/// through branches: `local i = find(s, " "); if i then return sub(s, 1, i -
/// 1), i end; return s, 1`. Luau inlines `local name, at = split(s)` as the
/// body with each `return` storing into the caller's locals, and a local the
/// body returns sharing the register of its result: `local i = find(s, " ");
/// local name; if i then name = sub(s, 1, i - 1) else name = s; i = 1 end`.
/// Returns that body, the stores in place of the returns, and the locals
/// standing for the results in order. A result is the body's own top-level
/// local when it is the only local returned in that position, no later
/// result reads it and no closure captures it; otherwise a fresh local
/// declared before its first store.
fn branch_tuple_return(body: &[Statement], parameters: &[RcLocal]) -> Option<(Vec<Statement>, Vec<RcLocal>)> {
    if !block_has_return(body) {
        return None;
    }
    let tree = unguard_returns(body)?;
    let mut leaves: Vec<Vec<RValue>> = Vec::new();
    collect_return_leaves(&tree, &mut leaves);
    let arity = leaves.first()?.len();
    // A call before the last value is cut to one result, as its store is; the
    // last value must be one value already.
    let fixed = |leaf: &Vec<RValue>| {
        let (last, rest) = leaf.split_last().unwrap();
        rest.iter().all(is_truncatable_return_value)
            && (is_scalar_return_value(last) || matches!(last, RValue::Select(Select::Call(_) | Select::MethodCall(_))))
    };
    if leaves.len() < 2 || arity < 2 || leaves.iter().any(|leaf| leaf.len() != arity || !fixed(leaf)) {
        return None;
    }
    let declared: Vec<RcLocal> = body
        .iter()
        .filter_map(|statement| match statement {
            Statement::Assign(assign) if assign.prefix => Some(assign.left.iter().filter_map(LValue::as_local).cloned()),
            _ => None,
        })
        .flatten()
        .filter(|local| !parameters.contains(local))
        .collect();
    // Locals one value declares in a branch: shared with a result, their
    // declaration is a store into it (`local integer = math.floor(number)`
    // inlined as `count = math.floor(number)`).
    let mut nested: Vec<RcLocal> = Vec::new();
    for statement in &tree {
        if let Statement::If(branch) = statement {
            branch_declarations(&branch.then_block.lock().0, &mut nested);
            branch_declarations(&branch.else_block.lock().0, &mut nested);
        }
    }
    let mut results: Vec<RcLocal> = Vec::with_capacity(arity);
    let mut fresh: Vec<RcLocal> = Vec::new();
    for slot in 0..arity {
        let mut own: Option<&RcLocal> = None;
        let mut unique = true;
        for leaf in &leaves {
            if let RValue::Local(local) = &leaf[slot]
                && (declared.contains(local) || nested.contains(local))
            {
                match own {
                    None => own = Some(local),
                    Some(other) if other != local => unique = false,
                    _ => {}
                }
            }
        }
        let shared = own.filter(|local| {
            unique
                && !results.contains(local)
                && !closures_capture_any(body, std::slice::from_ref(local))
                // The stores run in result order: a later result may not
                // read the local the store for this one overwrites.
                && leaves.iter().all(|leaf| {
                    leaf[slot + 1..].iter().all(|value| !value.values_read().iter().any(|read| *read == *local))
                })
        });
        match shared {
            Some(local) => {
                if nested.contains(local) {
                    fresh.push(local.clone());
                }
                results.push(local.clone());
            }
            None => {
                let result = RcLocal::default();
                fresh.push(result.clone());
                results.push(result);
            }
        }
    }
    let mut lowered = store_returns(&tree, &results);
    undeclare(&mut lowered, &fresh);
    // Each result declared without a value right before its first store,
    // those first stored in one statement together.
    let mut declarations: Vec<(usize, Vec<LValue>)> = Vec::new();
    for result in &fresh {
        let first_store = lowered.iter().position(|statement| {
            let mut written = FxHashSet::default();
            collect_written(std::slice::from_ref(statement), &mut written);
            written.contains(result)
        })?;
        match declarations.iter_mut().find(|(at, _)| *at == first_store) {
            Some((_, locals)) => locals.push(LValue::Local(result.clone())),
            None => declarations.push((first_store, vec![LValue::Local(result.clone())])),
        }
    }
    declarations.sort_by_key(|(at, _)| std::cmp::Reverse(*at));
    for (at, locals) in declarations {
        let mut declaration = Assign::new(locals, Vec::new());
        declaration.prefix = true;
        lowered.insert(at, declaration.into());
    }
    Some((lowered, results))
}

/// The locals declared, one per declaration, in `stmts` and the branches
/// of its `if`s.
fn branch_declarations(stmts: &[Statement], out: &mut Vec<RcLocal>) {
    for statement in stmts {
        match statement {
            Statement::Assign(assign) if assign.prefix => {
                if let [LValue::Local(local)] = assign.left.as_slice() {
                    out.push(local.clone());
                }
            }
            Statement::If(branch) => {
                branch_declarations(&branch.then_block.lock().0, out);
                branch_declarations(&branch.else_block.lock().0, out);
            }
            _ => {}
        }
    }
}

/// `stmts` with each declaration of one of `locals` a store into it.
fn undeclare(stmts: &mut [Statement], locals: &[RcLocal]) {
    for statement in stmts {
        match statement {
            Statement::Assign(assign) if assign.prefix && matches!(assign.left.as_slice(), [LValue::Local(local)] if locals.contains(local)) => {
                assign.prefix = false;
            }
            Statement::If(branch) => {
                undeclare(&mut branch.then_block.lock().0, locals);
                undeclare(&mut branch.else_block.lock().0, locals);
            }
            _ => {}
        }
    }
}


/// `stmts` with every `return` last in its block: a guard `if c then ...
/// return x end; rest` takes `rest` as its `else`. Refuses a `return` inside
/// a loop, a void `return` and a path that runs off the end.
fn unguard_returns(stmts: &[Statement]) -> Option<Vec<Statement>> {
    let mut out = Vec::with_capacity(stmts.len());
    for (index, statement) in stmts.iter().enumerate() {
        let rest = &stmts[index + 1..];
        let rest_is_empty = rest.iter().all(is_match_trivia);
        match statement {
            Statement::Return(ret) if ret.values.is_empty() => return None,
            Statement::Return(_) => {
                out.push(statement.clone());
                return rest_is_empty.then_some(out);
            }
            Statement::If(f) if statement_has_return(statement) => {
                let then_block = unguard_returns(&f.then_block.lock().0)?;
                let else_stmts = f.else_block.lock().0.clone();
                let else_block = if else_stmts.iter().all(is_match_trivia) && !rest_is_empty {
                    // `if c then ... return x end; rest`
                    unguard_returns(rest)?
                } else if rest_is_empty {
                    unguard_returns(&else_stmts)?
                } else {
                    return None;
                };
                out.push(If::new(f.condition.clone(), Block(then_block), Block(else_block)).into());
                return Some(out);
            }
            _ if statement_has_return(statement) => return None,
            _ => out.push(statement.clone()),
        }
    }
    None
}

fn statement_has_return(statement: &Statement) -> bool {
    block_has_return(std::slice::from_ref(statement))
}

/// The values of every `return` of a tree from [`unguard_returns`].
fn collect_return_leaves(stmts: &[Statement], out: &mut Vec<Vec<RValue>>) {
    for statement in stmts {
        match statement {
            Statement::Return(ret) => out.push(ret.values.clone()),
            Statement::If(f) => {
                collect_return_leaves(&f.then_block.lock().0, out);
                collect_return_leaves(&f.else_block.lock().0, out);
            }
            _ => {}
        }
    }
}

/// A tree from [`unguard_returns`] with each `return v1, v2, ...` storing
/// `results[k] = vk` instead; a result returning itself needs no store.
fn store_returns(stmts: &[Statement], results: &[RcLocal]) -> Vec<Statement> {
    let mut out = Vec::with_capacity(stmts.len() + results.len());
    for statement in stmts {
        match statement {
            Statement::Return(ret) => {
                for (result, value) in results.iter().zip(&ret.values) {
                    if !matches!(value, RValue::Local(local) if local == result) {
                        out.push(Assign::new(vec![LValue::Local(result.clone())], vec![value.clone()]).into());
                    }
                }
            }
            Statement::If(f) => out.push(
                If::new(
                    f.condition.clone(),
                    Block(store_returns(&f.then_block.lock().0, results)),
                    Block(store_returns(&f.else_block.lock().0, results)),
                )
                .into(),
            ),
            _ => out.push(statement.clone()),
        }
    }
    out
}

fn collect_targets(
    body: &Block,
    write_counts: &FxHashMap<RcLocal, usize>,
    single_valued: &FxHashSet<RcLocal>,
    captures: std::rc::Rc<crate::deinline_safety::CaptureSafety>,
    lines: Option<&std::rc::Rc<Evidence>>,
    pure: Option<&std::rc::Rc<fold::PureHelpers>>,
    orphans: &[Orphan],
    cache: &mut HelperCache,
) -> Vec<Target> {
    // P4: a write-once census (`write_counts`, computed once by the caller — see the
    // invariance note in `deinline`) replaces the old `Arc::count(&l) == 1` gate.
    // The refcount gate was both too STRICT (it dropped any helper that still has a
    // surviving direct call `f(...)`, since each call-site `RValue::Local(f)`
    // raises the count) and UNSTABLE across the fixed-point loop (the first
    // emitted `f(args)` clones the binder, so a multi-site target's count rises
    // above 1 and it is dropped on the next iteration — defeating the chained /
    // nested reconstruction P1/P6 rely on). The census instead counts WRITES to
    // the binder: a binder assigned only by its own `local f = function…end`
    // declaration (write_count == 1) is never reassigned, so an emitted `f(args)`
    // always resolves to this function — sound regardless of how many times `f`
    // is read/called elsewhere. Mirrors the §7 expression de-inliner's proven gate
    // (`expr_deinline::collect_expr_targets`); the census is shared (not copied) so
    // the two cannot drift.
    let mut decls: Vec<(RcLocal, Arc<Mutex<Function>>)> = Vec::new();
    each_closure_decl(&body.0, &mut |l, fa| {
        decls.push((l.clone(), fa.clone()));
    });

    let mut targets = Vec::new();
    for (f_local, func) in decls {
        crate::telemetry::count("candidate_binders", 1);
        // gate: the binder is written exactly once (its declaration) — never
        // reassigned, so `f(args)` is unambiguous (see the census note above).
        if write_counts.get(&f_local).copied().unwrap_or(0) != 1 {
            deinline_reject!(RejectReason::TargetStillReferenced, f_local, "<binder>");
            continue;
        }
        helper_targets(&f_local, &func, single_valued, &captures, lines, pure, None, &mut targets, cache);
    }
    // Orphans: functions only ever called where Luau inlined them, their
    // dead declarations kept aside ([`Orphan`]).
    for orphan in orphans {
        crate::telemetry::count("candidate_binders", 1);
        helper_targets(&orphan.binder, &orphan.function, single_valued, &captures, lines, pure, Some(orphan.scope), &mut targets, cache);
    }
    targets
}

/// The targets of the helper `func` bound to `f_local`, if it passes the
/// per-helper gates: its pattern, its discard variant and its
/// specialization variants. `orphan` is the scope of an orphan's kept-aside
/// declaration ([`Orphan`]), `None` for a declaration in the tree. What an
/// earlier collection found for the helper stands while its code is as it
/// was ([`HelperCache`]); only the gate reading the module's capture facts,
/// which any rewrite may change, is read anew.
fn helper_targets(
    f_local: &RcLocal,
    func: &Arc<Mutex<Function>>,
    single_valued: &FxHashSet<RcLocal>,
    captures: &std::rc::Rc<crate::deinline_safety::CaptureSafety>,
    lines: Option<&std::rc::Rc<Evidence>>,
    pure: Option<&std::rc::Rc<fold::PureHelpers>>,
    orphan: Option<Option<FnPtr>>,
    targets: &mut Vec<Target>,
    cache: &mut HelperCache,
) {
    let g = func.lock();
    let key = (Arc::as_ptr(func), f_local.stable_id());
    let mut found = cache.targets.remove(&key);
    let entry = match cache.helpers.entry(key) {
        std::collections::hash_map::Entry::Occupied(entry)
            if found.is_some() || !matches!(entry.get().analysis, HelperAnalysis::Accepted) => entry.into_mut(),
        entry => {
            let mut functions = vec![Arc::as_ptr(func)];
            functions_within(&g.body.0, &mut functions);
            let analysis = analyze_helper(f_local, func, &g, single_valued, captures, lines, pure);
            let (analysis, fresh) = match analysis {
                Ok(fresh) => (HelperAnalysis::Accepted, Some(fresh)),
                Err(refusal) => (refusal, None),
            };
            // An earlier version alike to the current one adds nothing, and
            // one of a helper refused now stays out: its body became too
            // little a copy to tell from the helpers it calls (a wrapper
            // whose earlier body is another helper's).
            if let Some(earlier) = cache.earlier.get(&key)
                && fresh.as_ref().is_none_or(|fresh| {
                    earlier.len() == fresh.len()
                        && earlier.iter().zip(fresh).all(|(a, b)| crate::factor_common_tails::block_alpha_eq(&a.pat, &b.pat))
                })
            {
                cache.earlier.remove(&key);
            }
            found = fresh;
            let helper = CachedHelper { functions, analysis };
            match entry {
                std::collections::hash_map::Entry::Occupied(mut entry) => {
                    entry.insert(helper);
                    entry.into_mut()
                }
                std::collections::hash_map::Entry::Vacant(entry) => entry.insert(helper),
            }
        }
    };
    match entry.analysis {
        HelperAnalysis::Refused(reason) => deinline_reject!(reason, f_local, g.name.as_deref().unwrap_or("<anon>")),
        // A reconstructed call adds a frame. The proof reads the current
        // module census, as each site's copy proof does ([`finish_unified`]).
        _ if captures.reads_frames(&g.body.0) => {
            deinline_reject!(RejectReason::UnsafeBody, f_local, g.name.as_deref().unwrap_or("<anon>"))
        }
        HelperAnalysis::RefusedLater(reason) => deinline_reject!(reason, f_local, g.name.as_deref().unwrap_or("<anon>")),
        HelperAnalysis::Accepted => {
            // Each candidate binder is accepted or refused once; its targets
            // (variants, an earlier body) are counted in `accepted_targets`.
            crate::telemetry::count("accepted_helpers", 1);
            crate::call_origins::register_callee(f_local.stable_id(), g.bytecode_proto_id);
            crate::reconstruction_stats::accept_helper(f_local.stable_id());
            let earlier = cache.earlier.remove(&key).unwrap_or_default();
            for mut target in found.unwrap_or_default().into_iter().chain(earlier) {
                // What it read of the earlier capture facts is read anew.
                target.captures = captures.clone();
                target.leading = Default::default();
                target.free_cells = Default::default();
                target.orphan = orphan;
                targets.push(target);
            }
        }
    }
}

/// What collecting found for each helper, by its function and binder, kept
/// while the helper's code is as it was: a rewrite in its body, or in a
/// function within it, drops it ([`HelperCache::forget_rewritten`]). The
/// analysis reads nothing else that changes: the write-once census and the
/// single-valued helpers are read once, and the capture facts only by the
/// capture/frame gates and lazily by the targets, all read anew. The targets of the
/// last collection come back for reuse rather than as copies.
#[derive(Default)]
struct HelperCache {
    helpers: FxHashMap<(FnPtr, u64), CachedHelper>,
    targets: FxHashMap<(FnPtr, u64), Vec<Target>>,
    /// Dual-version patterns: the targets a helper had before the first
    /// rewrite in its body, matched beside its current ones. A rewrite
    /// replaced an inlined copy of another helper by a call there; a copy
    /// of this helper at a site may still hold that code, where the call
    /// did not rebuild (another context, an ambiguous match). Both versions
    /// describe the same function exactly: the rewrite was proven.
    earlier: FxHashMap<(FnPtr, u64), Vec<Target>>,
}

struct CachedHelper {
    /// The helper's function and those within its body.
    functions: Vec<FnPtr>,
    analysis: HelperAnalysis,
}

#[derive(Clone, Copy)]
enum HelperAnalysis {
    /// Refused before the frame gate.
    Refused(RejectReason),
    /// Refused after it.
    RefusedLater(RejectReason),
    Accepted,
}

impl HelperCache {
    /// Forgets each helper whose code a rewrite in `bodies` changed.
    fn forget_rewritten(&mut self, bodies: &FxHashSet<Option<FnPtr>>) {
        if bodies.iter().all(Option::is_none) {
            // Only the chunk's own statements changed, in no helper.
            return;
        }
        self.helpers.retain(|_, helper| !helper.functions.iter().any(|function| bodies.contains(&Some(*function))));
    }

    /// Takes back the targets of the collection before: for the helpers
    /// still known, and as their earlier version for those rewritten first
    /// since (where it differs from what they are now).
    fn keep_targets(&mut self, targets: Vec<Target>) {
        self.targets.clear();
        let mut rewritten: FxHashMap<(FnPtr, u64), Vec<Target>> = FxHashMap::default();
        for mut target in targets {
            let key = (target.func_ptr, target.f_local.stable_id());
            if target.earlier_body {
                self.earlier.entry(key).or_default().push(target);
            } else if self.helpers.contains_key(&key) {
                self.targets.entry(key).or_default().push(target);
            } else if !self.earlier.contains_key(&key) {
                target.earlier_body = true;
                rewritten.entry(key).or_default().push(target);
            }
        }
        // Only a value helper whose whole body is `return V` keeps one: its
        // copies in one statement rebuild one per round ([`match_hosted_value`]),
        // so the later ones meet the rewritten body. Other helpers' copies
        // rebuilt in the round that rewrote the body, inner copies and all,
        // throughout the corpus: keeping theirs cost scans and changed no
        // file.
        for (key, targets) in rewritten {
            if targets.first().is_some_and(|target| target.hosted.is_some()) && !self.earlier.contains_key(&key) {
                self.earlier.insert(key, targets);
            }
        }
    }
}

/// The functions whose bodies `stmts` holds, at any depth.
fn functions_within(stmts: &[Statement], out: &mut Vec<FnPtr>) {
    for statement in stmts {
        statement.traverse_rvalues_ref(&mut |value| {
            if let RValue::Closure(closure) = value {
                out.push(Arc::as_ptr(&closure.function.0));
                functions_within(&closure.function.0.lock().body.0, out);
            }
        });
        match statement {
            Statement::If(branch) => {
                functions_within(&branch.then_block.lock().0, out);
                functions_within(&branch.else_block.lock().0, out);
            }
            Statement::While(node) => functions_within(&node.block.lock().0, out),
            Statement::Repeat(node) => functions_within(&node.block.lock().0, out),
            Statement::NumericFor(node) => functions_within(&node.block.lock().0, out),
            Statement::GenericFor(node) => functions_within(&node.block.lock().0, out),
            _ => {}
        }
    }
}

/// [`helper_targets`]' analysis of the helper `g` (`func`, bound to
/// `f_local`): its targets, or why it is refused. It reads the capture
/// facts for no gate.
fn analyze_helper(
    f_local: &RcLocal,
    func: &Arc<Mutex<Function>>,
    g: &Function,
    single_valued: &FxHashSet<RcLocal>,
    captures: &std::rc::Rc<crate::deinline_safety::CaptureSafety>,
    lines: Option<&std::rc::Rc<Evidence>>,
    pure: Option<&std::rc::Rc<fold::PureHelpers>>,
) -> Result<Vec<Target>, HelperAnalysis> {
    let f_local = f_local.clone();
    // P5-A: drop the `g.name.is_none()` gate. `g.name` is only the bytecode
    // debugname — never consumed by emission (the call/marker use `f_local`,
    // line ~1377) nor the formatter; only this gate and a debug-trace string
    // read it. Refusing a name-less closure therefore dropped the `name == 0`
    // subset of the IDENTICAL `local f = function…end` shape for no soundness
    // reason. (Variadic stays refused — see P5-B: `...`→multi-arg arity is
    // unprovable from the inlined body, so it is left for `body_unsafe`-style
    // refusal here.) Every soundness gate downstream is unchanged.
    if g.is_variadic {
        return Err(HelperAnalysis::Refused(RejectReason::Variadic));
    }
    // The capture/frame gates are [`helper_targets`]'.
    if body_unsafe(&g.body.0) {
        return Err(HelperAnalysis::Refused(RejectReason::UnsafeBody));
    }
    let (body, returns) = pattern_body(&g.body.0, &g.parameters);
    let (kind, falls_off) = match classify_returns(&body) {
        Some(classified) => classified,
        None => {
            // multi-return / mixed / bare-vararg leaf / non-terminal value return
            return Err(HelperAnalysis::RefusedLater(RejectReason::UnsupportedReturnShape));
        }
    };
    if !crate::deinline_safety::CaptureSafety::helper_within_shape_budget(&g.body) {
        return Err(HelperAnalysis::RefusedLater(RejectReason::ShapeBudget));
    }
    let pat = if falls_off { canon(&returning_nil(&body)) } else { canon(&body) };
    if pat.is_empty() {
        return Err(HelperAnalysis::RefusedLater(RejectReason::EmptyPattern));
    }
    let cps_loop_return = kind == TKind::Void && has_loop_void_return(&pat, false);
    let loop_exit_at = (kind == TKind::Value && !value_leaf_shape(&pat))
        .then(|| loop_return_split(&pat))
        .flatten();
    match kind {
        // Ordinary void targets must canon away every return.  A narrowly
        // recognized loop-return target is retained for the continuation-
        // proving CPS matcher below.
        TKind::Void => {
            if block_has_return(&pat) && !cps_loop_return {
                return Err(HelperAnalysis::RefusedLater(RejectReason::UnsupportedReturnShape));
            }
        }
        // value: every leaf must be a single value-return (the result),
        // or a return from inside a loop (`loop_return_split`,
        // `loop_exit_shape`).
        TKind::Value => {
            if !value_leaf_shape(&pat) && loop_exit_at.is_none() && !loop_exit_shape(&pat) {
                return Err(HelperAnalysis::RefusedLater(RejectReason::UnsupportedReturnShape));
            }
        }
    }
    if crate::env_flag!("DEINLINE_ANCHOR_TRACE") {
        let a = anchor_score(&pat, &g.parameters);
        let nc: usize = pat.iter().map(crate::deinline::dbg_stmt_node_count).sum();
        let nm = g.name.as_deref().unwrap_or("<none>");
        eprintln!(
            "ANCHORTRACE\tanchors={}\tstmts={}\tnodes={}\tkind={:?}\tname={}\tlocal={}\tcps={}",
            a,
            pat.len(),
            nc,
            match kind {
                TKind::Void => "Void",
                TKind::Value => "Value",
            },
            nm,
            f_local,
            cps_loop_return,
        );
    }
    // Below the readability floor, a helper is matched only where line
    // info shows its copies, all of them in a function or none (E1).
    let inlined = g.bytecode_proto_id.is_some_and(|proto| lines.is_some_and(|lines| lines.copies.inlined_anywhere(proto)));
    let exits_loop = loop_exit_at.is_some() || kind == TKind::Value && !value_leaf_shape(&pat);
    let evidence = anchor_score(&pat, &g.parameters) + LOOP_EXIT_ANCHORS * usize::from(exits_loop) < 2;
    if evidence && !inlined {
        return Err(HelperAnalysis::RefusedLater(RejectReason::LowAnchorScore));
    }
    // Written params (see `Target::written_params`) are matched as callee
    // locals: the site materialises them as `local L = ARG` copies, or
    // coalesced them into a dead caller local (`absorb_arguments`).
    let mut body_written: FxHashSet<RcLocal> = FxHashSet::default();
    collect_written(&g.body.0, &mut body_written);
    let written_params: Vec<RcLocal> = g
        .parameters
        .iter()
        .filter(|p| body_written.contains(*p))
        .cloned()
        .collect();
    let params: FxHashSet<RcLocal> = g
        .parameters
        .iter()
        .filter(|p| !body_written.contains(*p))
        .cloned()
        .collect();
    // F6a: parameters the body never READS. Build the read-set in ONE pass over
    // the RAW body (`g.body.0`) — O(body + params), not a per-param re-traversal,
    // and over the body the helper ACTUALLY runs, which decouples F6a soundness
    // from canon's drop-semantics (canon only ever removes read-free statements,
    // so this yields the identical set today, but is self-evidently correct even
    // if canon ever changes). `collect_reads` also enters the bodies of the
    // closures `body_unsafe` admits, so a read there counts too.
    //
    // A WRITTEN param needs no special case: it appears in the body as an
    // `LValue::Local(p)`, which `unify_local`'s param-identity branch forces the
    // candidate to write through the *same* callee local — impossible at the call
    // site (the caller writes a different register), so the whole match fails in
    // `unify_block` BEFORE `try_unify_site`'s args loop. That holds whether or not
    // the param is also read: a pure write-only `p = X` IS classified unread here
    // (it has zero reads), but it can still never receive a wrong `nil`, because
    // the site is refused upstream.
    let mut body_reads: FxHashSet<RcLocal> = FxHashSet::default();
    collect_reads(&g.body.0, &mut body_reads);
    let unread: FxHashSet<RcLocal> = g
        .parameters
        .iter()
        .filter(|p| !body_reads.contains(*p))
        .cloned()
        .collect();
    // §8 + P6: a Value target whose canon'd body is `<K leading non-branch
    // callee statements> ; <value branch>` is matched at the call site with the
    // RESULT-register decl INTERPOSED after those K leading statements (those
    // are the callee's own locals/effects, computed before the value is
    // produced). `value_leaf_shape` guarantees the value branch is `pat`'s
    // unique LAST statement and the prefix is return-free, so the prefix is
    // exactly `pat[..k]` with `k == pat.len() - 1`.
    //
    // §8 scoped this to K==1; P6 generalises to 1..=MAX_PREFIX. The prefix
    // statements must be NON-BRANCH (`Assign`/`Call`/`MethodCall`) for two
    // reasons: (1) it keeps the `pat0_kind` O(1) prefilter sound (canon
    // preserves the first surviving statement's variant, and these variants
    // survive canon unchanged — a leading `If` prefix would be folded/unguarded
    // and is left on the `AtResultDecl` path); (2) a branch in the prefix would
    // be a different inlining shape. Soundness is otherwise unchanged: every
    // whole-window analysis in `match_value_prefixed` (exact unify over the
    // union, region-write arg-safety, RESULT identity + never-read, callee-temp
    // liveness) runs over `prefix ++ region`, so K>1 cannot smuggle anything
    // past the gates the K==1 path already enforces. MAX_PREFIX bounds the
    // per-position work (the matcher's single per-width loop is unchanged).
    let (value_anchor, prefix_len) = value_anchor_of(kind, &pat, loop_exit_at);
    // The parameters a value leaf hands back as they are, and the one
    // every leaf does, if any.
    let mut leaves = Vec::new();
    if kind == TKind::Value && loop_exit_at.is_none() && value_leaf_shape(&pat) {
        value_leaves(&pat, &mut leaves);
    }
    let returned_param = |leaf: &RValue| match leaf {
        RValue::Local(local) if params.contains(local) => Some(local.clone()),
        _ => None,
    };
    let identity_params: Vec<RcLocal> =
        g.parameters.iter().filter(|p| leaves.iter().filter_map(returned_param).any(|l| l == **p)).cloned().collect();
    // One the body writes too: the copy's local for it holds the value.
    let returns_parameter = match leaves.split_first() {
        Some((RValue::Local(param), rest))
            if g.parameters.contains(param) && rest.iter().all(|leaf| matches!(leaf, RValue::Local(other) if other == param)) =>
        {
            Some(param.clone())
        }
        _ => None,
    };
    // Called for no result, a value helper runs its discard body.
    let discard = (kind == TKind::Value && loop_exit_at.is_none() && returns.is_empty())
        .then(|| discard_body(&body))
        .flatten()
        .map(|raw| (canon(&raw), raw))
        .filter(|(pattern, _)| !pattern.is_empty() && !block_has_return(pattern))
        .map(|(pattern, raw)| {
            let below_floor = anchor_score(&pattern, &g.parameters) < 2;
            (pattern, raw, below_floor)
        })
        .filter(|&(_, _, below_floor)| !below_floor || inlined);
    let common = TargetCommon {
        f_local: &f_local,
        func_ptr: Arc::as_ptr(&func),
        parameters: &g.parameters,
        params: &params,
        written_params: &written_params,
        unread: &unread,
        captures: &captures,
        proto: g.bytecode_proto_id,
        lines,
        own_lines: g.source_lines,
    };
    let mut target = common.target(kind, pat, &body);
    target.evidence = evidence;
    target.value_anchor = value_anchor;
    target.prefix_len = prefix_len;
    target.falls_off = falls_off;
    target.cps_loop_return = cps_loop_return;
    target.loop_exit_at = loop_exit_at;
    target.returns = returns;
    target.identity_params = identity_params;
    target.single_valued = single_valued.contains(&f_local);
    target.hosted = hosted_pattern(&target);
    // The outer local every leaf returns, if one.
    let returns_cell = match leaves.split_first() {
        Some((RValue::Local(cell), rest))
            if !g.parameters.contains(cell)
                && !target.locals.contains(cell)
                && rest.iter().all(|leaf| matches!(leaf, RValue::Local(other) if other == cell)) =>
        {
            Some(cell.clone())
        }
        _ => None,
    };
    let discard_target = discard.map(|(pattern, raw, below_floor)| Target {
        discarded: true,
        returns_parameter,
        returns_cell,
        single_valued: target.single_valued,
        evidence: evidence || below_floor,
        ..common.target(TKind::Void, pattern, &raw)
    });
    let variants = specialization_variants(&target, &common, &body);
    // The copies evaluated in place that only the size floors refuse are
    // matched where line info shows copies, by a twin of the target.
    let hosted_twin = (!evidence && inlined)
        .then(|| {
            let mut twin = common.target(kind, target.pat.clone(), &body);
            twin.evidence = true;
            twin.hosted_only = true;
            twin.single_valued = target.single_valued;
            twin.hosted = hosted_pattern(&twin);
            twin
        })
        .filter(|twin| twin.hosted.is_some());
    // A select returning a call, evaluated in place where one value is
    // taken (`p / (not c and 1 or part:GetScale())`), by a twin returning
    // its `and`/`or` form: not `single_valued`, [`hosted_spread`] takes no
    // other site.
    // With a prefix, the copy's select is folded into the statement using
    // it (`local n = tonumber(x); t.k = not n and 0.7 or ...`).
    let select_twin = (kind == TKind::Value && loop_exit_at.is_none())
        .then(|| select_return(&target.pat, &params))
        .flatten()
        .map(|(pattern, truthy)| {
            let (value_anchor, prefix_len) = value_anchor_of(kind, &pattern, None);
            let mut twin = common.target(kind, pattern, &body);
            twin.value_anchor = value_anchor;
            twin.prefix_len = prefix_len;
            twin.single_valued = target.single_valued;
            twin.evidence = target.evidence;
            twin.hosted_only = twin.pat.len() == 1;
            twin.select_truthy = truthy;
            twin.hosted = hosted_pattern(&twin);
            twin
        })
        .filter(|twin| !twin.hosted_only || twin.hosted.is_some());
    // Copies whose constant arguments Luau folded match a variant of their
    // own, which line evidence admits.
    let folded = g.bytecode_proto_id.is_some_and(|proto| lines.is_some_and(|lines| lines.copies.constants_in_copies_anywhere(proto)));
    let fold_twin = pure.and_then(|pure| fold_variant(&target, &common, &body, pure, folded));
    let mut found = vec![target];
    found.extend(discard_target);
    found.extend(variants);
    found.extend(hosted_twin);
    found.extend(select_twin);
    found.extend(fold_twin);
    Ok(found)
}

/// The fold variant of `t` (plan E2, rule (a)): its pattern, matched where
/// a value it computes from parameters only meets a literal of the site,
/// which Luau folded for constant arguments (`fade(part, 0.5)` leaves
/// `part.Transparency = 0.5` for `1 - k`, `linear(13)` the 0.21666666666666667
/// of `frames(n)`). Each match proves its equations ([`resolve_equations`]).
/// Line evidence admits it like a helper below the floor: in a function,
/// its matches with the calls of the helper already rebuilt there must be
/// exactly the helper's copies there. Only where the pattern has such a
/// value, other than one it returns whole.
fn fold_variant(t: &Target, common: &TargetCommon, raw: &[Statement], pure: &std::rc::Rc<fold::PureHelpers>, folded: bool) -> Option<Target> {
    if t.loop_exit_at.is_some() || t.cps_loop_return {
        return None;
    }
    let mut roots = Vec::new();
    if t.kind == TKind::Value {
        value_leaves(&t.pat, &mut roots);
    }
    // Whether `value` holds a value computed from parameters only that a
    // literal may stand for, where line info shows the copies refer to
    // number constants (`folded`), or a select a constant truth decides
    // ([`parameter_select`]), which loads none.
    fn folds(value: &RValue, t: &Target, pure: &fold::PureHelpers, roots: &[RValue], folded: bool) -> bool {
        if matches!(value, RValue::Closure(_)) {
            return false;
        }
        let is_param = |local: &RcLocal| t.params.contains(local);
        let site = (folded || text_concat(value))
            && !matches!(value, RValue::Literal(_) | RValue::Local(_))
            && fold::foldable(value, &is_param, pure)
            && t.params.iter().any(|param| fold::reads(value, param) > 0)
            && !roots.iter().any(|root| rvalue_exact_eq(root, value));
        site || parameter_select(value, &t.params).is_some() || !value.visit_rvalues(&mut |child| !folds(child, t, pure, roots, folded))
    }
    fn block_folds(stmts: &[Statement], t: &Target, pure: &fold::PureHelpers, roots: &[RValue], folded: bool) -> bool {
        stmts.iter().any(|statement| {
            !visit_stmt_rvalues(statement, &mut |value| !folds(value, t, pure, roots, folded))
                || nested_blocks(statement).iter().any(|block| block_folds(&block.lock().0, t, pure, roots, folded))
        })
    }
    if !block_folds(&t.pat, t, pure, &roots, folded) {
        return None;
    }
    let folds_truth = block_folds(&t.pat, t, pure, &roots, false);
    let mut variant = common.target(t.kind, t.pat.clone(), raw);
    variant.value_anchor = t.value_anchor;
    variant.prefix_len = t.prefix_len;
    variant.falls_off = t.falls_off;
    variant.returns = t.returns.clone();
    variant.identity_params = t.identity_params.clone();
    variant.single_valued = t.single_valued;
    variant.specializable = false;
    variant.truth_params = Vec::new();
    variant.optional_params = Vec::new();
    variant.evidence = true;
    variant.fold = Some(pure.clone());
    variant.folds_truth = folds_truth;
    variant.fold_roots = roots;
    variant.hosted = hosted_pattern(&variant);
    Some(variant)
}

/// `x .. "text"` or `"text" .. x`: a concatenation with nonempty text of the
/// helper's own, which Luau folds with a constant string argument (`label
/// .. " is not a number"` with `"Gold"`), the text then in the copy.
fn text_concat(value: &RValue) -> bool {
    matches!(value, RValue::Binary(binary)
        if binary.operation == BinaryOperation::Concat
            && [&binary.left, &binary.right].iter().any(|side| matches!(side.as_ref(), RValue::Literal(Literal::String(text)) if !text.is_empty())))
}

/// Where a value pattern's result sits at its sites ([`ValueAnchor`]), and
/// the number of statements before its value branch.
fn value_anchor_of(kind: TKind, pat: &[Statement], loop_exit_at: Option<usize>) -> (ValueAnchor, usize) {
    if kind == TKind::Value && pat.len() >= 2 && loop_exit_at.is_none() {
        let k = pat.len() - 1;
        if !narrow_prefix_only() || narrow_prefix(pat) {
            return (ValueAnchor::AtPrefix, k);
        }
    }
    (ValueAnchor::AtResultDecl, 0)
}

/// Whether the prefix of the value pattern `pat` is what the value-site
/// locator took before it had no prefix limit: one to four statements, none
/// a branch. Such a target never tries the result-first form
/// ([`match_value`]) after the prefixed ones; a wider one still does.
fn narrow_prefix(pat: &[Statement]) -> bool {
    const MAX_PREFIX: usize = 4;
    let k = pat.len().saturating_sub(1);
    (1..=MAX_PREFIX).contains(&k)
        && pat[..k].iter().all(|s| matches!(s, Statement::Assign(_) | Statement::Call(_) | Statement::MethodCall(_)))
}

/// `MEDAL_DEINLINE_LEGACY_VALUE` (diagnostic): the value-site locator of
/// before, a prefix of at most four statements without a branch, and no
/// own-local result ([`match_own_local_value`]).
fn narrow_prefix_only() -> bool {
    crate::env_flag!("MEDAL_DEINLINE_LEGACY_VALUE")
}

/// Specialization variants of `t`: a copy Luau made for a constant argument
/// that it folded away may have another shape than the body (`Copy(v,
/// true)` drops the `if not deep` around the rest: `local function DeepCopy
/// ... end; r = DeepCopy(v)`). For each truth parameter ([`Target::truth_params`])
/// and each constant giving another statement count, the specialized body
/// is matched as a target of its own, through every site shape its kind
/// has, the constant passed for the parameter ([`Target::inferred`]). A void
/// copy shorter than its body is the base target's own Tier B already
/// ([`match_void`]); only a longer one gets a variant. Where both constants
/// give one shape, the copy says nothing of the argument: no variant. A
/// variant stands only where the copy is larger than its call
/// ([`specialization_is_honest`]). Built once per helper.
fn specialization_variants(t: &Target, common: &TargetCommon, raw: &[Statement]) -> Vec<Target> {
    let inlined = common.proto.is_some_and(|proto| common.lines.is_some_and(|lines| lines.copies.inlined_anywhere(proto)));
    if t.truth_params.is_empty()
        || t.truth_params.len() > MAX_TRUTH_PARAMS
        || t.loop_exit_at.is_some()
        || t.cps_loop_return
        || !t.returns.is_empty()
    {
        return Vec::new();
    }
    let mut variants = Vec::new();
    for param in &t.truth_params {
        let specialize = |truth: InferredTruth| {
            // `canon` deep-copies every block-bearing statement, avoiding
            // mutation of the recovered function body's shared Arcs.
            let mut specialized = t.canon_pat();
            specialize_block(&mut specialized, &FxHashMap::from_iter([(param.clone(), RValue::Literal(truth.literal()))]));
            canon(&specialized)
        };
        // A flag passed last that only switches extra work on, where `nil`
        // specializes the body alike, is left out ([`omittable`]).
        let falsy = if t.optional_params.contains(param) {
            InferredTruth::Nil
        } else if omittable(t, param)
            && crate::factor_common_tails::block_alpha_eq(&specialize(InferredTruth::False), &specialize(InferredTruth::Nil))
        {
            InferredTruth::Omitted
        } else {
            InferredTruth::False
        };
        let mut shapes: Vec<(InferredTruth, Vec<Statement>, bool)> = Vec::new();
        for truth in [InferredTruth::True, falsy] {
            let specialized = specialize(truth);
            let changed = match t.kind {
                TKind::Value => specialized.len() != t.pat.len() && value_leaf_shape(&specialized),
                TKind::Void => specialized.len() > t.pat.len() && !block_has_return(&specialized),
            };
            // Below the floor, a variant needs line evidence too.
            if changed {
                let below_floor = anchor_score(&specialized, &t.param_order) < 2;
                if !below_floor || inlined {
                    shapes.push((truth, specialized, below_floor));
                }
            }
        }
        if let [(_, a, _), (_, b, _)] = shapes.as_slice()
            && crate::factor_common_tails::block_alpha_eq(a, b)
        {
            continue;
        }
        for (truth, pattern, below_floor) in shapes {
            let (value_anchor, prefix_len) = value_anchor_of(t.kind, &pattern, None);
            let mut variant = common.target(t.kind, pattern, raw);
            variant.value_anchor = value_anchor;
            variant.prefix_len = prefix_len;
            variant.falls_off = t.falls_off;
            variant.single_valued = t.single_valued;
            variant.specializable = false;
            variant.truth_params = Vec::new();
            variant.optional_params = Vec::new();
            variant.inferred = Some((param.clone(), truth));
            variant.evidence = t.evidence || below_floor;
            variants.push(variant);
        }
    }
    variants
}

/// The facts a helper's targets share, whatever pattern each matches.
struct TargetCommon<'a> {
    f_local: &'a RcLocal,
    func_ptr: FnPtr,
    parameters: &'a [RcLocal],
    params: &'a FxHashSet<RcLocal>,
    written_params: &'a [RcLocal],
    unread: &'a FxHashSet<RcLocal>,
    captures: &'a std::rc::Rc<crate::deinline_safety::CaptureSafety>,
    proto: Option<usize>,
    lines: Option<&'a std::rc::Rc<Evidence>>,
    own_lines: crate::source_lines::SourceLines,
}

impl TargetCommon<'_> {
    /// A target matching `pat`, the canonical form of `raw`, with the facts
    /// that pattern decides; the value-shape fields are left at their
    /// defaults for the caller to set.
    fn target(&self, kind: TKind, pat: Vec<Statement>, raw: &[Statement]) -> Target {
        let params = self.params;
        let reshaped = branch_conditions_read_any(&pat, params)
            || (kind == TKind::Void && specializable_leading_concat(&pat, params, self.captures));
        // Folded declarations change where a copy starts only from the first,
        // and only where line info, if any, shows copies with a number the
        // helper lacks.
        let (foldable, head_folds) = foldable_statements(&pat, params);
        let head_folds = head_folds && self.lines.zip(self.proto).is_none_or(|(lines, proto)| {
            lines.copies.new_numbers_in_copies(proto, &pattern_numbers(&pat))
        });
        let specializable = reshaped || head_folds;
        let (truth_params, optional_params) = truth_tested_params(&pat, params, self.parameters);
        let specialized_floor = if reshaped || !truth_params.is_empty() { 0 } else { pat.len() - foldable };
        let mut locals: FxHashSet<RcLocal> = FxHashSet::default();
        collect_declared_locals(&pat, &mut locals);
        for p in params {
            locals.remove(p);
        }
        locals.extend(self.written_params.iter().cloned());
        // The window starts at the body: the copies of written parameters
        // before it are taken in afterwards (`absorb_arguments`).
        let pat0_kind = std::mem::discriminant(&pat[0]);
        let pat0_anchor_key = stmt_anchor_key(&pat[0]);
        let pat_nodes = pat.iter().map(dbg_stmt_node_count).sum();
        // Read now, while no function body is locked by a scan: a pattern's
        // literals may be the very ones a scan holds.
        let private_closures = private_closures(&pat);
        Target {
            f_local: self.f_local.clone(),
            func_ptr: self.func_ptr,
            kind,
            pat_raw_len: raw.len(),
            pat_spine_len: tail_spine_len(raw),
            pat_nodes,
            focused: true,
            value_anchor: ValueAnchor::AtResultDecl,
            prefix_len: 0,
            pat0_kind,
            pat0_anchor_key,
            pat,
            params: params.clone(),
            locals,
            param_order: self.parameters.to_vec(),
            written_params: self.written_params.to_vec(),
            unread: self.unread.clone(),
            leading: Default::default(),
            free_cells: Default::default(),
            specializable,
            specialized_floor,
            truth_params,
            optional_params,
            specializations: Default::default(),
            falls_off: false,
            cps_loop_return: false,
            loop_exit_at: None,
            returns: Vec::new(),
            identity_params: Vec::new(),
            discarded: false,
            assigns: false,
            returns_parameter: None,
            single_valued: false,
            hosted: None,
            returns_cell: None,
            inferred: None,
            private_closures,
            orphan: None,
            earlier_body: false,
            proto: self.proto,
            evidence: false,
            hosted_only: false,
            fold: None,
            fold_roots: Vec::new(),
            lines: self.lines.cloned(),
            own_lines: self.own_lines,
            select_truthy: Vec::new(),
            folds_truth: false,
            captures: self.captures.clone(),
            search: Default::default(),
            canon_pat: Default::default(),
            tested_params: Default::default(),
            own_literals: Default::default(),
        }
    }
}

/// [`Target::private_closures`] of `pattern`: a local assigned one shared
/// function literal (`local function f`, or `local f; f = function` where
/// the literal reads `f`) and nothing else, read only as a callee and by
/// the one capture of its own literal.
fn private_closures(pattern: &[Statement]) -> FxHashSet<RcLocal> {
    // Each local assigned a shared literal, with how many times; and each
    // init-less declaration.
    fn walk(stmts: &[Statement], literals: &mut FxHashMap<RcLocal, usize>, declared: &mut FxHashMap<RcLocal, usize>) {
        for statement in stmts {
            if let Statement::Assign(assign) = statement
                && let [LValue::Local(local)] = assign.left.as_slice()
            {
                match assign.right.as_slice() {
                    [RValue::Closure(closure)] if closure.function.0.lock().closure_constant.is_some() => {
                        *literals.entry(local.clone()).or_default() += 1;
                    }
                    [] if assign.prefix => *declared.entry(local.clone()).or_default() += 1,
                    _ => {}
                }
            }
            match statement {
                Statement::If(branch) => {
                    walk(&branch.then_block.lock().0, literals, declared);
                    walk(&branch.else_block.lock().0, literals, declared);
                }
                Statement::While(node) => walk(&node.block.lock().0, literals, declared),
                Statement::Repeat(node) => walk(&node.block.lock().0, literals, declared),
                Statement::NumericFor(node) => walk(&node.block.lock().0, literals, declared),
                Statement::GenericFor(node) => walk(&node.block.lock().0, literals, declared),
                _ => {}
            }
        }
    }
    let mut found = FxHashSet::default();
    let (mut literals, mut declared) = (FxHashMap::default(), FxHashMap::default());
    walk(pattern, &mut literals, &mut declared);
    if literals.is_empty() {
        return found;
    }
    let mut writes = FxHashMap::default();
    crate::expr_deinline::collect_write_counts(pattern, &mut writes);
    for (binder, assigned) in literals {
        let declarations = declared.get(&binder).copied().unwrap_or(0);
        if assigned != 1 || declarations > 1 || writes.get(&binder).copied() != Some(1 + declarations) {
            continue;
        }
        // Every read a callee, but the one capture its own literal makes.
        let (mut calls, mut captures) = (0, 0);
        count_callee_reads(pattern, &binder, &mut calls, &mut captures);
        if captures <= 1 && count_local_reads(pattern, &binder) == calls + captures {
            found.insert(binder);
        }
    }
    found
}

/// The reads of `local` in `stmts` as the callee of a call, and its
/// captures by function literals, at any depth, function bodies included.
fn count_callee_reads(stmts: &[Statement], local: &RcLocal, calls: &mut usize, captures: &mut usize) {
    fn value(value: &RValue, local: &RcLocal, calls: &mut usize, captures: &mut usize) {
        match value {
            RValue::Call(call) | RValue::Select(Select::Call(call))
                if matches!(call.value.as_ref(), RValue::Local(callee) if callee == local) =>
            {
                *calls += 1;
            }
            RValue::Closure(closure) => {
                *captures += closure.upvalues.iter().filter(|upvalue| matches!(upvalue, Upvalue::Copy(l) | Upvalue::Ref(l) if l == local)).count();
                count_callee_reads(&closure.function.0.lock().body.0, local, calls, captures);
            }
            _ => {}
        }
        value_children(value, local, calls, captures);
    }
    fn value_children(parent: &RValue, local: &RcLocal, calls: &mut usize, captures: &mut usize) {
        if matches!(parent, RValue::Closure(_)) {
            return;
        }
        parent.visit_rvalues(&mut |child| {
            value(child, local, calls, captures);
            true
        });
    }
    for statement in stmts {
        if let Statement::Call(call) = statement
            && matches!(call.value.as_ref(), RValue::Local(callee) if callee == local)
        {
            *calls += 1;
        }
        visit_stmt_rvalues(statement, &mut |v| {
            value(v, local, calls, captures);
            true
        });
        match statement {
            Statement::If(branch) => {
                count_callee_reads(&branch.then_block.lock().0, local, calls, captures);
                count_callee_reads(&branch.else_block.lock().0, local, calls, captures);
            }
            Statement::While(node) => count_callee_reads(&node.block.lock().0, local, calls, captures),
            Statement::Repeat(node) => count_callee_reads(&node.block.lock().0, local, calls, captures),
            Statement::NumericFor(node) => count_callee_reads(&node.block.lock().0, local, calls, captures),
            Statement::GenericFor(node) => count_callee_reads(&node.block.lock().0, local, calls, captures),
            _ => {}
        }
    }
}

/// The values a value pattern's leaves return: its last statement's
/// `return X`, or the leaves of the arms of the `if` ending it.
fn value_leaves(stmts: &[Statement], out: &mut Vec<RValue>) {
    match stmts.iter().rev().find(|statement| !is_match_trivia(statement)) {
        Some(Statement::Return(ret)) => out.extend(ret.values.first().cloned()),
        Some(Statement::If(branch)) => {
            value_leaves(&branch.then_block.lock().0, out);
            value_leaves(&branch.else_block.lock().0, out);
        }
        _ => {}
    }
}

/// The body Luau runs for an inlined call whose value is unused: each
/// `return X` evaluates `X` only for its effects (`compileExprSide`), which
/// is nothing for a local, a global, a constant or a function literal, and
/// the call itself for a call, then leaves the copy. `None` for any other
/// leaf, whose evaluation the copy keeps in a form no statement here spells.
fn discard_body(stmts: &[Statement]) -> Option<Vec<Statement>> {
    let mut out = Vec::with_capacity(stmts.len() + 1);
    for statement in stmts {
        match statement {
            Statement::Return(ret) => {
                match ret.values.as_slice() {
                    [] | [RValue::Local(_) | RValue::Global(_) | RValue::Literal(_) | RValue::Closure(_)] => {}
                    [RValue::Call(call) | RValue::Select(Select::Call(call))] => out.push(Statement::Call(call.clone())),
                    [RValue::MethodCall(call) | RValue::Select(Select::MethodCall(call))] => {
                        out.push(Statement::MethodCall(call.clone()))
                    }
                    _ => return None,
                }
                out.push(Statement::Return(Return::default()));
            }
            Statement::If(branch) => {
                let then_block = discard_body(&branch.then_block.lock().0)?;
                let else_block = discard_body(&branch.else_block.lock().0)?;
                out.push(If::new(branch.condition.clone(), Block(then_block), Block(else_block)).into());
            }
            // A `return` from inside a loop leaves it too: not this shape.
            other if statement_has_return(other) => return None,
            other => out.push(other.clone()),
        }
    }
    Some(out)
}

/// Decide the return shape: `Void` (no value returns), `Value` (single scalar
/// value on every path), or refuse (`None`) for multi-return, mixed void/value,
/// a non-scalar value (call/method/vararg/select — arity unprovable), or a body
/// whose value returns are not all terminal leaves after canonicalization.
/// With the flag `Target::falls_off`: a value function that may also return
/// nothing is matched as [`returning_nil`] of its body.
fn classify_returns(body: &[Statement]) -> Option<(TKind, bool)> {
    let mut has_void = false;
    let mut has_value = false;
    if returns_bad(body, &mut has_void, &mut has_value) {
        return None;
    }
    if !has_value {
        return Some((TKind::Void, false));
    }
    if !has_void {
        let pattern = canon(body);
        if value_leaf_shape(&pattern) || loop_return_split(&pattern).is_some() || loop_exit_shape(&pattern) {
            return Some((TKind::Value, false));
        }
    }
    let filled = canon(&returning_nil(body));
    (value_leaf_shape(&filled) || loop_return_split(&filled).is_some()).then_some((TKind::Value, true))
}

/// What a value return from inside a loop counts toward the anchor floor
/// (`anchor_score`): its copies leave the loop through a stored result, a
/// flag and a `break` (`match_value_loop`), which plain caller code does not
/// write, so it passes the floor alone (`for i = 1, #t do if t[i] == v then
/// return i end end`).
const LOOP_EXIT_ANCHORS: usize = 2;

/// A value helper returning from inside a loop: `PRE; for … do … return x …
/// end; TAIL`, where `PRE` returns nothing, every `return` of the loop gives
/// one value outside any loop nested in it, and `TAIL` is a value leaf shape
/// (`value_leaf_shape`). Returns the loop's index in `pattern`. Its copies
/// store the value and leave the loop through a flag ([`match_value_loop`]).
fn loop_return_split(pattern: &[Statement]) -> Option<usize> {
    let at = pattern.iter().position(|statement| {
        matches!(statement, Statement::GenericFor(_) | Statement::NumericFor(_) | Statement::While(_))
            && statement_has_return(statement)
    })?;
    let mut found = false;
    let exits = match &pattern[at] {
        Statement::GenericFor(node) => exits_once(&node.block.lock().0, &mut found),
        Statement::NumericFor(node) => exits_once(&node.block.lock().0, &mut found),
        Statement::While(node) => exits_once(&node.block.lock().0, &mut found),
        _ => false,
    };
    (exits && found && !block_has_return(&pattern[..at]) && value_leaf_shape(&pattern[at + 1..])).then_some(at)
}

/// A helper that builds several values in its own locals and returns them:
/// `local total = 0; local function set(...) ... end; local function
/// key(...) ... end; return set, key`. Luau inlines `local set, key =
/// makeTrack(x)` as the body alone, the caller's locals taking the place of
/// the returned ones. Returns the body before the `return` and the returned
/// locals, when that is exactly what a site can show:
/// * two or more values: distinct locals, each declared by a top-level
///   statement (a single value is a [`TKind::Value`] target), then any
///   parameters the body never writes, which hand back the arguments
///   (`return names, list` -> `local names = toNames(children)`);
/// * no other `return`, so every call reaches this one;
/// * no closure of the body captures the locals. A captured one is shared
///   with the caller's code at the site, but a snapshot after a call, so a
///   later write to it would be seen differently.
fn local_tuple_return<'a>(body: &'a [Statement], parameters: &[RcLocal]) -> Option<(&'a [Statement], Vec<RcLocal>)> {
    let (Statement::Return(ret), rest) = body.split_last()? else {
        return None;
    };
    if ret.values.len() < 2 || block_has_return(rest) {
        return None;
    }
    let mut returned: Vec<RcLocal> = Vec::with_capacity(ret.values.len());
    let mut written: Option<FxHashSet<RcLocal>> = None;
    for value in &ret.values {
        let RValue::Local(local) = value else { return None };
        if parameters.contains(local) {
            // The caller passed it, so its value is already the caller's.
            let written = written.get_or_insert_with(|| {
                let mut written = FxHashSet::default();
                collect_written(rest, &mut written);
                written
            });
            if written.contains(local) {
                return None;
            }
            continue;
        }
        // Locals first: one after a parameter would need a placeholder.
        if written.is_some() || returned.contains(local) {
            return None;
        }
        returned.push(local.clone());
    }
    if returned.is_empty() {
        return None;
    }
    let declared = |local: &RcLocal| {
        rest.iter().any(|statement| {
            matches!(statement, Statement::Assign(a)
                if a.prefix && a.left.iter().any(|l| matches!(l, LValue::Local(x) if x == local)))
        })
    };
    if !returned.iter().all(declared) || closures_capture_any(rest, &returned) {
        return None;
    }
    Some((rest, returned))
}

/// Whether a closure created by `stmts` captures one of `locals`. A closure
/// nested in another reaches an outer local only through its parent's
/// captures, so closure bodies are not entered.
fn closures_capture_any(stmts: &[Statement], locals: &[RcLocal]) -> bool {
    fn in_value(value: &RValue, locals: &[RcLocal]) -> bool {
        if let RValue::Closure(closure) = value {
            return closure.upvalues.iter().any(|upvalue| {
                let (Upvalue::Copy(captured) | Upvalue::Ref(captured)) = upvalue;
                locals.contains(captured)
            });
        }
        let mut found = false;
        value.visit_rvalues(&mut |child| {
            found = in_value(child, locals);
            !found
        });
        found
    }
    stmts.iter().any(|statement| {
        let mut found = false;
        visit_stmt_rvalues(statement, &mut |value| {
            found = in_value(value, locals);
            !found
        });
        found
            || match statement {
                Statement::If(f) => {
                    closures_capture_any(&f.then_block.lock().0, locals)
                        || closures_capture_any(&f.else_block.lock().0, locals)
                }
                Statement::While(w) => closures_capture_any(&w.block.lock().0, locals),
                Statement::Repeat(r) => closures_capture_any(&r.block.lock().0, locals),
                Statement::NumericFor(nf) => closures_capture_any(&nf.block.lock().0, locals),
                Statement::GenericFor(gf) => closures_capture_any(&gf.block.lock().0, locals),
                _ => false,
            }
    })
}

/// `body` with every exit that returns nothing returning `nil`: a void
/// `return`, and the end of the body where it can be reached. This is the
/// copy Luau inlines for a single result, which stores `nil` on those paths
/// (`if c then r = x else r = nil end` for `if c then return x end`).
fn returning_nil(body: &[Statement]) -> Vec<Statement> {
    fn fill(stmts: &[Statement]) -> Vec<Statement> {
        let mut out: Vec<Statement> = stmts.iter().map(fill_statement).collect();
        if !matches!(out.last(), Some(Statement::Return(_))) && !ends_in_if_returning(&out) {
            out.push(Return::new(vec![RValue::Literal(Literal::Nil)]).into());
        }
        out
    }
    fn ends_in_if_returning(stmts: &[Statement]) -> bool {
        // An `if` at the end was filled arm by arm; both arms now return.
        matches!(stmts.last(), Some(Statement::If(f))
            if matches!(f.then_block.lock().0.last(), Some(Statement::Return(_)))
                && matches!(f.else_block.lock().0.last(), Some(Statement::Return(_))))
    }
    fn fill_statement(statement: &Statement) -> Statement {
        match statement {
            Statement::Return(r) if r.values.is_empty() => Return::new(vec![RValue::Literal(Literal::Nil)]).into(),
            Statement::If(f) => If::new(
                f.condition.clone(),
                Block(fill_nested(&f.then_block.lock().0)),
                Block(fill_nested(&f.else_block.lock().0)),
            )
            .into(),
            other => other.clone(),
        }
    }
    // Inside an `if` arm, the end falls through to what follows the `if`:
    // only void returns change there. The body's last `if` is filled whole.
    fn fill_nested(stmts: &[Statement]) -> Vec<Statement> {
        stmts.iter().map(fill_statement).collect()
    }
    let mut out = fill_nested(body);
    match out.last_mut() {
        Some(Statement::If(f)) => {
            let filled = If::new(f.condition.clone(), Block(fill(&f.then_block.lock().0)), Block(fill(&f.else_block.lock().0)));
            *out.last_mut().unwrap() = filled.into();
        }
        Some(Statement::Return(_)) => {}
        _ => out.push(Return::new(vec![RValue::Literal(Literal::Nil)]).into()),
    }
    out
}

fn returns_bad(stmts: &[Statement], has_void: &mut bool, has_value: &mut bool) -> bool {
    for s in stmts {
        let bad = match s {
            Statement::Return(r) => {
                if r.values.is_empty() {
                    *has_void = true;
                    false
                } else if r.values.len() == 1 {
                    *has_value = true;
                    // P7-A: a single-value return is admissible if it is TRUNCATABLE
                    // — a scalar, or a call/method-call leaf (`return g(x)`) which a
                    // single-LHS `RESULT = g(x)` inlined site truncates to exactly
                    // one value (the candidate shape itself proves the arity). A
                    // bare `...`/`Select::VarArg` is still refused (no provable
                    // single-value truncation point).
                    !is_truncatable_return_value(&r.values[0])
                } else {
                    true // multi-value return
                }
            }
            Statement::If(f) => {
                returns_bad(&f.then_block.lock().0, has_void, has_value)
                    || returns_bad(&f.else_block.lock().0, has_void, has_value)
            }
            Statement::While(w) => returns_bad(&w.block.lock().0, has_void, has_value),
            Statement::Repeat(r) => returns_bad(&r.block.lock().0, has_void, has_value),
            Statement::NumericFor(nf) => returns_bad(&nf.block.lock().0, has_void, has_value),
            Statement::GenericFor(gf) => returns_bad(&gf.block.lock().0, has_void, has_value),
            _ => false,
        };
        if bad {
            return true;
        }
    }
    false
}

pub(crate) fn is_scalar_return_value(rv: &RValue) -> bool {
    !matches!(
        rv,
        RValue::Call(_) | RValue::MethodCall(_) | RValue::VarArg(_) | RValue::Select(_)
    )
}

/// P7-A: a return value admissible for a Value target on the RESULT-decl path.
/// Superset of `is_scalar_return_value` that ALSO admits a call/method-call leaf
/// (`return g(x)`): at the inlined site such a leaf was lowered to a single-LHS
/// `RESULT = g(x)`, which Lua truncates to exactly one value — so the candidate
/// shape itself proves the arity, and the reconstruction `local RESULT = f(args)`
/// (also single-LHS) truncates identically. A bare `...` / `Select::VarArg` is
/// still refused: its multi-value spread has no provable single-value truncation
/// point. SOUND ONLY on the RESULT-decl path: the (Return, Assign) unify arm
/// requires `ca.left.len() == 1`, so a multi-value site (`local a, b = g(x)`)
/// never matches; the void-tail path (`value_tail_ret`) keeps its own call-leaf
/// refusal; and the §7 expression de-inliner keeps the stricter
/// `is_scalar_return_value` (its expression slot may be a multi-value position).
fn is_truncatable_return_value(rv: &RValue) -> bool {
    !matches!(rv, RValue::VarArg(_) | RValue::Select(Select::VarArg(_)))
}

/// Value targets are only sound when, after `canon`, every `return X` is a
/// terminal leaf. A `return` in a prefix statement or loop body would skip a
/// suffix that the lowered `RESULT = X` candidate still runs.
fn value_leaf_shape(stmts: &[Statement]) -> bool {
    let Some((last, prefix)) = stmts.split_last() else {
        return false;
    };
    if block_has_return(prefix) {
        return false;
    }
    match last {
        // P7-A: a call/method leaf is admissible here (truncated by the single-LHS
        // RESULT lowering); bare `...`/`Select::VarArg` stays refused.
        Statement::Return(r) => r.values.len() == 1 && is_truncatable_return_value(&r.values[0]),
        Statement::If(f) => {
            let then_ok = value_leaf_shape(&f.then_block.lock().0);
            let else_ok = {
                let else_block = f.else_block.lock();
                !else_block.0.is_empty() && value_leaf_shape(&else_block.0)
            };
            then_ok && else_ok
        }
        _ => false,
    }
}

pub(crate) fn each_closure_decl(
    stmts: &[Statement],
    f: &mut impl FnMut(&RcLocal, &Arc<Mutex<Function>>),
) {
    for s in stmts {
        // Register a target only for a direct `local x = function ... end`.
        if let Statement::Assign(a) = s {
            if a.prefix
                && a.left.len() == 1
                && a.right.len() == 1
                && let LValue::Local(l) = &a.left[0]
                && let RValue::Closure(c) = &a.right[0]
            {
                f(l, &c.function.0);
            }
        }
        // Recurse into nested statement blocks ...
        match s {
            Statement::If(fi) => {
                each_closure_decl(&fi.then_block.lock().0, f);
                each_closure_decl(&fi.else_block.lock().0, f);
            }
            Statement::While(w) => each_closure_decl(&w.block.lock().0, f),
            Statement::Repeat(r) => each_closure_decl(&r.block.lock().0, f),
            Statement::NumericFor(nf) => each_closure_decl(&nf.block.lock().0, f),
            Statement::GenericFor(gf) => each_closure_decl(&gf.block.lock().0, f),
            _ => {}
        }
        // ... and descend into EVERY closure body, wherever it appears (call
        // arguments, table values, ...), to find local closure declarations
        // nested inside — `deinline_block` likewise recurses into those bodies.
        visit_stmt_rvalues(s, &mut |rv| {
            each_closure_in_rvalue(rv, f);
            true
        });
    }
}

fn each_closure_in_rvalue(rv: &RValue, f: &mut impl FnMut(&RcLocal, &Arc<Mutex<Function>>)) {
    match rv {
        RValue::Closure(c) => each_closure_decl(&c.function.0.lock().body.0, f),
        RValue::Call(c) => {
            each_closure_in_rvalue(&c.value, f);
            for a in &c.arguments {
                each_closure_in_rvalue(a, f);
            }
        }
        RValue::MethodCall(m) => {
            each_closure_in_rvalue(&m.value, f);
            for a in &m.arguments {
                each_closure_in_rvalue(a, f);
            }
        }
        RValue::Index(ix) => {
            each_closure_in_rvalue(&ix.left, f);
            each_closure_in_rvalue(&ix.right, f);
        }
        RValue::Unary(u) => each_closure_in_rvalue(&u.value, f),
        RValue::Binary(b) => {
            each_closure_in_rvalue(&b.left, f);
            each_closure_in_rvalue(&b.right, f);
        }
        RValue::Table(t) => {
            for (k, v) in &t.0 {
                if let Some(k) = k {
                    each_closure_in_rvalue(k, f);
                }
                each_closure_in_rvalue(v, f);
            }
        }
        RValue::Select(Select::Call(c)) => {
            each_closure_in_rvalue(&c.value, f);
            for a in &c.arguments {
                each_closure_in_rvalue(a, f);
            }
        }
        RValue::Select(Select::MethodCall(m)) => {
            each_closure_in_rvalue(&m.value, f);
            for a in &m.arguments {
                each_closure_in_rvalue(a, f);
            }
        }
        RValue::IfExpression(e) => {
            each_closure_in_rvalue(&e.condition, f);
            each_closure_in_rvalue(&e.then_value, f);
            each_closure_in_rvalue(&e.else_value, f);
        }
        _ => {}
    }
}

/// A body we refuse to treat as a de-inline pattern: contains gotos/labels,
/// comments, upvalue-close, lifter-internal for-nodes, or a nested closure whose
/// bytecode provenance is unavailable.
/// Return shape is handled separately by `classify_returns`.
pub(crate) fn body_unsafe(stmts: &[Statement]) -> bool {
    stmts.iter().any(|s| {
        // A nested closure is matchable only when the lifter retained its exact
        // bytecode prototype id. `unify_closure` additionally proves the ordered
        // capture modes and mapped upvalues. Synthetic/unknown closures remain
        // refused; structural identity guessing would be unsound.
        if stmt_rvalues(s)
            .iter()
            .any(|rv| rvalue_has_unproven_closure(rv))
        {
            return true;
        }
        match s {
            Statement::Comment(_)
            | Statement::Goto(_)
            | Statement::Label(_)
            | Statement::Close(_)
            | Statement::NumForInit(_)
            | Statement::NumForNext(_)
            | Statement::GenericForInit(_)
            | Statement::GenericForNext(_) => true,
            // return shape (void/value/reject) is decided by `classify_returns`.
            Statement::If(f) => {
                body_unsafe(&f.then_block.lock().0) || body_unsafe(&f.else_block.lock().0)
            }
            Statement::While(w) => body_unsafe(&w.block.lock().0),
            Statement::Repeat(r) => body_unsafe(&r.block.lock().0),
            Statement::NumericFor(nf) => body_unsafe(&nf.block.lock().0),
            Statement::GenericFor(gf) => body_unsafe(&gf.block.lock().0),
            _ => false,
        }
    })
}

fn rvalue_has_unproven_closure(rv: &RValue) -> bool {
    match rv {
        RValue::Closure(closure) => closure.function.0.lock().bytecode_proto_id.is_none(),
        RValue::Index(i) => {
            rvalue_has_unproven_closure(&i.left) || rvalue_has_unproven_closure(&i.right)
        }
        RValue::Unary(u) => rvalue_has_unproven_closure(&u.value),
        RValue::Binary(b) => {
            rvalue_has_unproven_closure(&b.left) || rvalue_has_unproven_closure(&b.right)
        }
        RValue::Call(c) => {
            rvalue_has_unproven_closure(&c.value)
                || c.arguments.iter().any(rvalue_has_unproven_closure)
        }
        RValue::MethodCall(m) => {
            rvalue_has_unproven_closure(&m.value)
                || m.arguments.iter().any(rvalue_has_unproven_closure)
        }
        RValue::Table(t) => t.0.iter().any(|(k, v)| {
            k.as_ref().is_some_and(rvalue_has_unproven_closure) || rvalue_has_unproven_closure(v)
        }),
        RValue::Select(Select::Call(c)) => {
            rvalue_has_unproven_closure(&c.value)
                || c.arguments.iter().any(rvalue_has_unproven_closure)
        }
        RValue::Select(Select::MethodCall(m)) => {
            rvalue_has_unproven_closure(&m.value)
                || m.arguments.iter().any(rvalue_has_unproven_closure)
        }
        RValue::IfExpression(e) => {
            rvalue_has_unproven_closure(&e.condition)
                || rvalue_has_unproven_closure(&e.then_value)
                || rvalue_has_unproven_closure(&e.else_value)
        }
        _ => false,
    }
}

fn block_has_return(stmts: &[Statement]) -> bool {
    stmts.iter().any(|s| match s {
        Statement::Return(_) => true,
        Statement::If(f) => {
            block_has_return(&f.then_block.lock().0) || block_has_return(&f.else_block.lock().0)
        }
        Statement::While(w) => block_has_return(&w.block.lock().0),
        Statement::Repeat(r) => block_has_return(&r.block.lock().0),
        Statement::NumericFor(nf) => block_has_return(&nf.block.lock().0),
        Statement::GenericFor(gf) => block_has_return(&gf.block.lock().0),
        _ => false,
    })
}

pub(crate) fn collect_declared_locals(stmts: &[Statement], out: &mut FxHashSet<RcLocal>) {
    for s in stmts {
        match s {
            Statement::Assign(a) if a.prefix => {
                for l in &a.left {
                    if let LValue::Local(x) = l {
                        out.insert(x.clone());
                    }
                }
            }
            Statement::If(f) => {
                collect_declared_locals(&f.then_block.lock().0, out);
                collect_declared_locals(&f.else_block.lock().0, out);
            }
            Statement::While(w) => collect_declared_locals(&w.block.lock().0, out),
            Statement::Repeat(r) => collect_declared_locals(&r.block.lock().0, out),
            Statement::NumericFor(nf) => {
                out.insert(nf.counter.clone());
                collect_declared_locals(&nf.block.lock().0, out);
            }
            Statement::GenericFor(gf) => {
                out.extend(gf.res_locals.iter().cloned());
                collect_declared_locals(&gf.block.lock().0, out);
            }
            _ => {}
        }
    }
}

pub(crate) fn collect_written(stmts: &[Statement], out: &mut FxHashSet<RcLocal>) {
    for s in stmts {
        match s {
            Statement::Assign(a) => {
                for l in &a.left {
                    if let LValue::Local(x) = l {
                        out.insert(x.clone());
                    }
                }
            }
            Statement::NumericFor(nf) => {
                out.insert(nf.counter.clone());
                collect_written(&nf.block.lock().0, out);
            }
            Statement::GenericFor(gf) => {
                for x in &gf.res_locals {
                    out.insert(x.clone());
                }
                collect_written(&gf.block.lock().0, out);
            }
            Statement::SetList(sl) => {
                out.insert(sl.object_local.clone());
            }
            Statement::If(f) => {
                collect_written(&f.then_block.lock().0, out);
                collect_written(&f.else_block.lock().0, out);
            }
            Statement::While(w) => collect_written(&w.block.lock().0, out),
            Statement::Repeat(r) => collect_written(&r.block.lock().0, out),
            _ => {}
        }
        // also any writes performed inside closures in this statement's rvalues
        // (a closure that captures and writes an upvalue) — by `RcLocal` identity
        // these are the same locals after `link_upvalues`.
        visit_stmt_rvalues(s, &mut |rv| {
            collect_written_in_closures(rv, out);
            true
        });
    }
}

/// The locals evaluating `value` reads the values of: a closure captures by
/// reference a cell, read when the closure runs, so only its copies count
/// (`{ Disconnect = function() done = true end }` reads no `done`).
fn reads_on_evaluation(value: &RValue) -> Vec<&RcLocal> {
    let mut by_reference: FxHashMap<RcLocal, usize> = FxHashMap::default();
    let mut count = |value: &RValue| {
        if let RValue::Closure(closure) = value {
            for upvalue in &closure.upvalues {
                if let Upvalue::Ref(local) = upvalue {
                    *by_reference.entry(local.clone()).or_default() += 1;
                }
            }
        }
    };
    count(value);
    value.traverse_rvalues_ref(&mut count);
    value.values_read().into_iter().filter(|read| match by_reference.get_mut(*read) {
        Some(left) if *left > 0 => {
            *left -= 1;
            false
        }
        _ => true,
    }).collect()
}

fn collect_written_in_closures(rv: &RValue, out: &mut FxHashSet<RcLocal>) {
    match rv {
        RValue::Closure(c) => collect_written(&c.function.0.lock().body.0, out),
        RValue::Call(c) => {
            collect_written_in_closures(&c.value, out);
            for a in &c.arguments {
                collect_written_in_closures(a, out);
            }
        }
        RValue::MethodCall(m) => {
            collect_written_in_closures(&m.value, out);
            for a in &m.arguments {
                collect_written_in_closures(a, out);
            }
        }
        RValue::Index(i) => {
            collect_written_in_closures(&i.left, out);
            collect_written_in_closures(&i.right, out);
        }
        RValue::Unary(u) => collect_written_in_closures(&u.value, out),
        RValue::Binary(b) => {
            collect_written_in_closures(&b.left, out);
            collect_written_in_closures(&b.right, out);
        }
        RValue::Table(t) => {
            for (k, val) in &t.0 {
                if let Some(k) = k {
                    collect_written_in_closures(k, out);
                }
                collect_written_in_closures(val, out);
            }
        }
        RValue::Select(Select::Call(c)) => {
            collect_written_in_closures(&c.value, out);
            for a in &c.arguments {
                collect_written_in_closures(a, out);
            }
        }
        RValue::Select(Select::MethodCall(m)) => {
            collect_written_in_closures(&m.value, out);
            for a in &m.arguments {
                collect_written_in_closures(a, out);
            }
        }
        RValue::IfExpression(e) => {
            collect_written_in_closures(&e.condition, out);
            collect_written_in_closures(&e.then_value, out);
            collect_written_in_closures(&e.else_value, out);
        }
        _ => {}
    }
}

/// How specific a helper's pattern is: its fixed names
/// ([`anchors_in_block`]) and the outer locals it uses. An outer local
/// (`particles` in `if p then particles:AbsoluteEmit(p) end`) unifies only
/// with itself, like a global; a parameter or a local of the body binds to
/// anything.
fn anchor_score(pattern: &[Statement], parameters: &[RcLocal]) -> usize {
    let mut used = FxHashSet::default();
    collect_reads(pattern, &mut used);
    collect_written(pattern, &mut used);
    let mut own = FxHashSet::default();
    collect_declared_locals(pattern, &mut own);
    let outer = used.iter().filter(|l| !own.contains(*l) && !parameters.contains(l)).count();
    anchors_in_block(pattern) + outer
}

fn anchors_in_block(stmts: &[Statement]) -> usize {
    let mut n = 0;
    for s in stmts {
        anchors_in_stmt(s, &mut n);
    }
    n
}

// Instrumentation only: count rvalue nodes + nested statements in a pattern stmt.
pub(crate) fn dbg_stmt_node_count(s: &Statement) -> usize {
    let mut n = 1usize;
    crate::deinline::visit_stmt_rvalues(s, &mut |rv| {
        n += dbg_rvalue_node_count(rv);
        true
    });
    match s {
        Statement::If(f) => {
            n += f
                .then_block
                .lock()
                .0
                .iter()
                .map(dbg_stmt_node_count)
                .sum::<usize>();
            n += f
                .else_block
                .lock()
                .0
                .iter()
                .map(dbg_stmt_node_count)
                .sum::<usize>();
        }
        Statement::While(w) => {
            n += w
                .block
                .lock()
                .0
                .iter()
                .map(dbg_stmt_node_count)
                .sum::<usize>()
        }
        Statement::Repeat(r) => {
            n += r
                .block
                .lock()
                .0
                .iter()
                .map(dbg_stmt_node_count)
                .sum::<usize>()
        }
        Statement::NumericFor(nf) => {
            n += nf
                .block
                .lock()
                .0
                .iter()
                .map(dbg_stmt_node_count)
                .sum::<usize>()
        }
        Statement::GenericFor(gf) => {
            n += gf
                .block
                .lock()
                .0
                .iter()
                .map(dbg_stmt_node_count)
                .sum::<usize>()
        }
        _ => {}
    }
    n
}

fn dbg_rvalue_node_count(rv: &RValue) -> usize {
    1 + rv
        .rvalues()
        .iter()
        .map(|c| dbg_rvalue_node_count(c))
        .sum::<usize>()
}

fn anchors_in_stmt(s: &Statement, n: &mut usize) {
    match s {
        Statement::Assign(a) => {
            for l in &a.left {
                anchors_in_lvalue(l, n);
            }
            for r in &a.right {
                anchors_in_rvalue(r, n);
            }
        }
        Statement::Call(c) => {
            anchors_in_rvalue(&c.value, n);
            for a in &c.arguments {
                anchors_in_rvalue(a, n);
            }
        }
        Statement::MethodCall(m) => {
            *n += 1;
            anchors_in_rvalue(&m.value, n);
            for a in &m.arguments {
                anchors_in_rvalue(a, n);
            }
        }
        Statement::If(f) => {
            anchors_in_rvalue(&f.condition, n);
            for s in &f.then_block.lock().0 {
                anchors_in_stmt(s, n);
            }
            for s in &f.else_block.lock().0 {
                anchors_in_stmt(s, n);
            }
        }
        Statement::While(w) => {
            anchors_in_rvalue(&w.condition, n);
            for s in &w.block.lock().0 {
                anchors_in_stmt(s, n);
            }
        }
        Statement::Repeat(r) => {
            anchors_in_rvalue(&r.condition, n);
            for s in &r.block.lock().0 {
                anchors_in_stmt(s, n);
            }
        }
        Statement::NumericFor(nf) => {
            anchors_in_rvalue(&nf.initial, n);
            anchors_in_rvalue(&nf.limit, n);
            anchors_in_rvalue(&nf.step, n);
            for s in &nf.block.lock().0 {
                anchors_in_stmt(s, n);
            }
        }
        Statement::GenericFor(gf) => {
            for r in &gf.right {
                anchors_in_rvalue(r, n);
            }
            for s in &gf.block.lock().0 {
                anchors_in_stmt(s, n);
            }
        }
        Statement::SetList(sl) => {
            for v in &sl.values {
                anchors_in_rvalue(v, n);
            }
            if let Some(tail) = &sl.tail {
                anchors_in_rvalue(tail, n);
            }
        }
        Statement::Return(r) => {
            for v in &r.values {
                anchors_in_rvalue(v, n);
            }
        }
        _ => {}
    }
}

fn anchors_in_lvalue(l: &LValue, n: &mut usize) {
    match l {
        LValue::Global(_) => *n += 1,
        LValue::Index(i) => {
            anchors_in_rvalue(&i.left, n);
            anchors_in_rvalue(&i.right, n);
        }
        LValue::Local(_) => {}
    }
}

pub(crate) fn anchors_in_rvalue(rv: &RValue, n: &mut usize) {
    match rv {
        RValue::Global(_) | RValue::Literal(Literal::String(_)) => *n += 1,
        // A closure of a known prototype matches only another instance of
        // that prototype (`unify_closure`): as specific as any pattern gets.
        RValue::Closure(c) if c.function.0.lock().bytecode_proto_id.is_some() => *n += 2,
        RValue::Index(i) => {
            anchors_in_rvalue(&i.left, n);
            anchors_in_rvalue(&i.right, n);
        }
        RValue::Unary(u) => anchors_in_rvalue(&u.value, n),
        RValue::Binary(b) => {
            anchors_in_rvalue(&b.left, n);
            anchors_in_rvalue(&b.right, n);
        }
        // Luau `if c then a else b` expression. Without this arm the `_ => {}`
        // below would count ZERO anchors for an `IfExpression`-rooted body — the
        // exact shape the §7 expression de-inliner extracts pre-`normalize_conditions`
        // (`if C then V else false`) — and silently fail its `anchors >= 2` cost gate.
        RValue::IfExpression(e) => {
            anchors_in_rvalue(&e.condition, n);
            anchors_in_rvalue(&e.then_value, n);
            anchors_in_rvalue(&e.else_value, n);
        }
        RValue::Call(c) => {
            anchors_in_rvalue(&c.value, n);
            for a in &c.arguments {
                anchors_in_rvalue(a, n);
            }
        }
        RValue::MethodCall(m) => {
            *n += 1;
            anchors_in_rvalue(&m.value, n);
            for a in &m.arguments {
                anchors_in_rvalue(a, n);
            }
        }
        RValue::Table(t) => {
            for (k, v) in &t.0 {
                if let Some(k) = k {
                    anchors_in_rvalue(k, n);
                }
                anchors_in_rvalue(v, n);
            }
        }
        RValue::Select(Select::Call(c)) => {
            anchors_in_rvalue(&c.value, n);
            for a in &c.arguments {
                anchors_in_rvalue(a, n);
            }
        }
        RValue::Select(Select::MethodCall(m)) => {
            *n += 1;
            anchors_in_rvalue(&m.value, n);
            for a in &m.arguments {
                anchors_in_rvalue(a, n);
            }
        }
        _ => {}
    }
}

