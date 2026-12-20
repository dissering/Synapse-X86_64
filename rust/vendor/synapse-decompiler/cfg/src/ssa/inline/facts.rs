//! Read-only facts for one block during a single `inline_rvalues` invocation.
//! The block's statement positions and both group maps are fixed in this
//! interval. Callers must invalidate every statement that they mutate. The
//! cache is discarded before cleanup can remove, move, or fold statements.
//! Only integer group IDs and booleans are retained, never AST/local owners.
use ast::{LocalRw, RcLocal, Statement};
use ast::FxIndexMap as IndexMap;
use rustc_hash::{FxHashMap, FxHashSet};

const MIN_CACHED_STATEMENTS: usize = 4;
const MAX_CACHED_SLOTS: usize = 16_384;

#[derive(Debug, PartialEq, Eq)]
pub(super) struct StatementFacts {
    pub read_groups: Vec<usize>,
    pub write_groups: Vec<usize>,
    pub writes_upvalue: bool,
    /// Reads a captured cell that a call could write (not a read-only capture).
    pub reads_capture: bool,
    pub observable: bool,
    pub single_rhs_observable: Option<bool>,
}

impl StatementFacts {
    fn new(
        statement: &Statement,
        local_to_group: &FxHashMap<RcLocal, usize>,
        upvalue_to_group: &IndexMap<RcLocal, RcLocal>,
        readonly_capture_ids: &FxHashSet<u64>,
        observability_reuses: &mut u64,
    ) -> Self {
        let single_rhs = statement.as_assign().filter(|assign| assign.right.len() == 1);
        let single_rhs_effect = single_rhs.map(|assign| ast::is_observable(&assign.right[0]));
        let local_destinations = single_rhs.is_some_and(|assign| assign.left.iter().all(|left| left.as_local().is_some()));
        // Local destinations have no effects. For this common SSA assignment
        // shape, the statement and its one RHS have identical observability.
        // Keep captured reads as a separate, stricter movement constraint.
        let observable = if local_destinations {
            *observability_reuses += 1;
            single_rhs_effect.unwrap()
        } else {
            ast::statement_is_observable(statement)
        };
        let mut facts = Self {
            read_groups: Vec::new(),
            write_groups: Vec::new(),
            writes_upvalue: false,
            reads_capture: false,
            observable,
            single_rhs_observable: single_rhs_effect,
        };
        let mut reads_upvalue = false;
        statement.visit_local_reads(&mut |local| {
            if let Some(&group) = local_to_group.get(local) { facts.read_groups.push(group); }
            let upvalue = upvalue_to_group.contains_key(local);
            reads_upvalue |= upvalue;
            facts.reads_capture |= upvalue && !readonly_capture_ids.contains(&local.stable_id());
            true
        });
        // With local destinations the statement's reads are exactly its RHS
        // reads. Reuse the census above, keeping *all* upvalues distinct from
        // the stricter mutable-capture motion barrier. Indexed destinations
        // still need the RHS-only query; an empty capture map needs no query.
        if facts.single_rhs_observable == Some(false) && !upvalue_to_group.is_empty() {
            facts.single_rhs_observable = Some(if local_destinations {
                reads_upvalue
            } else {
                single_rhs.unwrap().right[0].any_local_read(&mut |local| upvalue_to_group.contains_key(local))
            });
        }
        statement.visit_local_writes(&mut |local| {
            if let Some(&group) = local_to_group.get(local) { facts.write_groups.push(group); }
            facts.writes_upvalue |= upvalue_to_group.contains_key(local);
            true
        });
        #[cfg(test)]
        assert_eq!(facts, Self::new_reference(statement, local_to_group, upvalue_to_group, readonly_capture_ids));
        facts
    }

    #[cfg(test)]
    fn new_reference(
        statement: &Statement,
        local_to_group: &FxHashMap<RcLocal, usize>,
        upvalue_to_group: &IndexMap<RcLocal, RcLocal>,
        readonly_capture_ids: &FxHashSet<u64>,
    ) -> Self {
        let reads = statement.values_read();
        let writes = statement.values_written();
        Self {
            read_groups: reads
                .iter()
                .filter_map(|local| local_to_group.get(*local).copied())
                .collect(),
            write_groups: writes
                .iter()
                .filter_map(|local| local_to_group.get(*local).copied())
                .collect(),
            writes_upvalue: writes
                .iter()
                .any(|local| upvalue_to_group.contains_key(*local)),
            reads_capture: reads.iter().any(|local| {
                upvalue_to_group.contains_key(*local) && !readonly_capture_ids.contains(&local.stable_id())
            }),
            observable: ast::statement_is_observable(statement),
            single_rhs_observable: statement
                .as_assign()
                .filter(|assign| assign.right.len() == 1)
                .map(|assign| {
                    let value = &assign.right[0];
                    ast::is_observable(value)
                        || value
                            .values_read()
                            .iter()
                            .any(|local| upvalue_to_group.contains_key(*local))
                }),
        }
    }
}

#[derive(Default, Clone, Copy)]
pub(super) struct Statistics {
    pub hits: u64,
    pub misses: u64,
    pub uncached: u64,
    pub invalidations: u64,
    pub evictions: u64,
    pub slots: u64,
    pub observability_reuses: u64,
}

impl Statistics {
    pub fn add(&mut self, other: Self) {
        self.hits += other.hits;
        self.misses += other.misses;
        self.uncached += other.uncached;
        self.invalidations += other.invalidations;
        self.evictions += other.evictions;
        self.slots += other.slots;
        self.observability_reuses += other.observability_reuses;
    }

    pub fn record(self) {
        if ast::telemetry::enabled() {
            ast::telemetry::count("ssa_fact_cache_hits", self.hits);
            ast::telemetry::count("ssa_fact_cache_misses", self.misses);
            ast::telemetry::count("ssa_fact_cache_uncached", self.uncached);
            ast::telemetry::count("ssa_fact_cache_invalidations", self.invalidations);
            ast::telemetry::count("ssa_fact_cache_evictions", self.evictions);
            ast::telemetry::count("ssa_fact_cache_slots", self.slots);
            ast::telemetry::count("ssa_fact_observability_reuses", self.observability_reuses);
        }
    }
}

pub(super) struct Cache<'a> {
    local_to_group: &'a FxHashMap<RcLocal, usize>,
    upvalue_to_group: &'a IndexMap<RcLocal, RcLocal>,
    readonly_capture_ids: &'a FxHashSet<u64>,
    slots: Vec<Option<(usize, StatementFacts)>>,
    scratch: Option<StatementFacts>,
    statistics: Statistics,
}

impl<'a> Cache<'a> {
    pub fn new(
        statements: usize,
        local_to_group: &'a FxHashMap<RcLocal, usize>,
        upvalue_to_group: &'a IndexMap<RcLocal, RcLocal>,
        readonly_capture_ids: &'a FxHashSet<u64>,
    ) -> Self {
        Self::with_limit(
            statements,
            MAX_CACHED_SLOTS,
            local_to_group,
            upvalue_to_group,
            readonly_capture_ids,
        )
    }

    fn with_limit(
        statements: usize,
        limit: usize,
        local_to_group: &'a FxHashMap<RcLocal, usize>,
        upvalue_to_group: &'a IndexMap<RcLocal, RcLocal>,
        readonly_capture_ids: &'a FxHashSet<u64>,
    ) -> Self {
        let count = if statements >= MIN_CACHED_STATEMENTS {
            statements.min(limit)
        } else {
            0
        };
        Self {
            local_to_group,
            upvalue_to_group,
            readonly_capture_ids,
            slots: (0..count).map(|_| None).collect(),
            scratch: None,
            statistics: Statistics {
                slots: count as u64,
                ..Statistics::default()
            },
        }
    }

    /// Large blocks retain the same bounded cache budget as smaller ones.
    /// Tags distinguish positions sharing a slot; eviction changes cost only.
    /// The common within-budget block avoids the modulo operation entirely.
    fn slot_index(&self, index: usize) -> Option<usize> {
        let count = self.slots.len();
        if count == 0 { None }
        else if index < count { Some(index) }
        else { Some(index % count) }
    }

    pub fn get(&mut self, index: usize, statement: &Statement) -> &StatementFacts {
        if let Some(slot_index) = self.slot_index(index) {
            let slot = &mut self.slots[slot_index];
            if slot.as_ref().is_some_and(|(cached_index, _)| *cached_index == index) {
                self.statistics.hits += 1;
                // Exercise the invalidation contract on every real cache hit
                // in debug/CI runs. Release builds do not recompute the facts.
                debug_assert_eq!(
                    &slot.as_ref().unwrap().1,
                    &StatementFacts::new(statement, self.local_to_group, self.upvalue_to_group,
                        self.readonly_capture_ids, &mut 0),
                    "SSA inline statement facts were not invalidated",
                );
            } else {
                self.statistics.evictions += u64::from(slot.is_some());
                self.statistics.misses += 1;
                *slot = Some((index, StatementFacts::new(
                    statement,
                    self.local_to_group,
                    self.upvalue_to_group,
                    self.readonly_capture_ids,
                    &mut self.statistics.observability_reuses,
                )));
            }
            &slot.as_ref().unwrap().1
        } else {
            self.statistics.uncached += 1;
            self.scratch = Some(StatementFacts::new(
                statement,
                self.local_to_group,
                self.upvalue_to_group,
                self.readonly_capture_ids,
                &mut self.statistics.observability_reuses,
            ));
            self.scratch.as_ref().unwrap()
        }
    }

    pub fn invalidate(&mut self, index: usize) {
        if let Some(slot_index) = self.slot_index(index) {
            let slot = &mut self.slots[slot_index];
            if slot.as_ref().is_some_and(|(cached_index, _)| *cached_index == index) {
                *slot = None;
                self.statistics.invalidations += 1;
            }
        }
    }

    pub fn statistics(&self) -> Statistics {
        self.statistics
    }
}

