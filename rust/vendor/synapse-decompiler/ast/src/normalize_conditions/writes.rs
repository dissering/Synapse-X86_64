//! Write-only facts for condition normalization. All consumers ask whether a
//! local is written exactly once in a function and its descendant closures.
//! One DFS gives each function a write-position interval; per-local positions
//! answer that question without rescanning descendants at every closure depth.

use rustc_hash::{FxHashMap, FxHashSet};

use crate::{Block, LocalRw, RValue, RcLocal, Statement, Traverse};

#[derive(Clone, Copy)]
pub(super) struct Interval {
    start: usize,
    end: usize,
}

enum Positions {
    One(usize),
    Many(Vec<usize>),
}

impl Positions {
    fn add(&mut self, position: usize) {
        match self {
            Self::One(first) => *self = Self::Many(vec![*first, position]),
            Self::Many(positions) => positions.push(position),
        }
    }

    fn single(&self, interval: Interval) -> bool {
        match self {
            Self::One(position) => interval.start <= *position && *position < interval.end,
            Self::Many(positions) => {
                let first = positions.partition_point(|position| *position < interval.start);
                positions.get(first).is_some_and(|position| *position < interval.end)
                    && positions.get(first + 1).is_none_or(|position| *position >= interval.end)
            }
        }
    }
}

pub(super) struct WriteIndex {
    scopes: FxHashMap<usize, Interval>,
    locals: FxHashMap<u64, Positions>,
    statements: u64,
    legacy_statements: u64,
    writes: usize,
    limited: bool,
}

#[derive(Clone, Copy)]
struct Limits {
    blocks: usize,
    positions: usize,
    positions_per_local: usize,
    position_slack: usize,
}

const INDEX_LIMITS: Limits = Limits {
    blocks: 65_536,
    positions: 262_144,
    positions_per_local: 8,
    position_slack: 1_024,
};

impl WriteIndex {
    pub(super) fn new(block: &Block) -> Option<Self> {
        #[cfg(test)]
        if REFERENCE_USAGE.with(std::cell::Cell::get) { return None; }
        Self::with_limits(block, INDEX_LIMITS)
    }

    fn with_limits(block: &Block, limits: Limits) -> Option<Self> {
        let mut index = Self {
            scopes: Default::default(), locals: Default::default(), statements: 0,
            legacy_statements: 0, writes: 0, limited: false,
        };
        let complete = index.block(block, &mut FxHashSet::default(), true, 1, limits);
        crate::telemetry::count("normalize_write_index_attempts", 1);
        crate::telemetry::count("normalize_write_index_statements", index.statements);
        crate::telemetry::count("normalize_write_index_writes", index.writes as u64);
        crate::telemetry::count(if complete { "normalize_write_index_accepted" }
            else { "normalize_write_index_refused" }, 1);
        if complete {
            crate::telemetry::count("normalize_write_census_repeated_statement_visits_avoided",
                index.legacy_statements - index.statements);
        } else if index.limited {
            crate::telemetry::count("normalize_write_index_budget_refused", 1);
        }
        complete.then_some(index)
    }

    fn record(&mut self, local: &RcLocal) {
        let position = self.writes;
        self.writes += 1;
        self.locals.entry(local.stable_id()).and_modify(|positions| positions.add(position))
            .or_insert(Positions::One(position));
    }

    fn block(&mut self, block: &Block, seen: &mut FxHashSet<usize>, function: bool,
        depth: u64, limits: Limits) -> bool {
        let identity = block as *const Block as usize;
        // The normalizer revisits shared bodies in occurrence order. Keep its
        // established per-function snapshot path for DAGs and cyclic graphs.
        if !seen.insert(identity) { return false; }
        if seen.len() > limits.blocks {
            self.limited = true;
            return false;
        }
        let start = self.writes;
        for statement in &block.0 {
            self.statements += 1;
            self.legacy_statements += depth;
            // The legacy usage collector descends only through direct RHS
            // roots, whereas normalization also enters indexed-LHS closures.
            // Do not accidentally add those bodies to ancestor write counts.
            let mut lhs_closure = false;
            statement.visit_lvalues(&mut |left| {
                left.traverse_rvalues_ref(&mut |value| lhs_closure |= matches!(value, RValue::Closure(_)));
                !lhs_closure
            });
            if lhs_closure { return false; }
            if !statement.visit_local_writes(&mut |local| {
                self.record(local);
                // A repeatedly assigned single local must not make this index
                // arbitrarily larger than the old distinct-local map. Both
                // relative and absolute budgets choose only the algorithm;
                // refusal keeps the exact unbounded write-only snapshot path.
                self.limited = self.writes > limits.positions
                    || self.writes > self.locals.len() * limits.positions_per_local + limits.position_slack;
                !self.limited
            }) { return false; }
            let mut complete = true;
            crate::inline_temps::collect_closures_in_statement(statement, &mut |closure| {
                if complete {
                    complete = closure.function.try_lock()
                        .is_some_and(|function| self.block(&function.body, seen, true, depth + 1, limits));
                }
            });
            if !complete { return false; }
            let mut child = |block: &parking_lot::Mutex<Block>| {
                block.try_lock().is_some_and(|block| self.block(&block, seen, false, depth, limits))
            };
            if !visit_blocks(statement, &mut child) { return false; }
        }
        if function { self.scopes.insert(identity, Interval { start, end: self.writes }); }
        true
    }
}

pub(super) enum FunctionWrites<'a> {
    Indexed(&'a WriteIndex, Interval),
    Direct(FxHashMap<u64, u8>),
    #[cfg(test)]
    Reference(FxHashMap<RcLocal, crate::inline_temps::Usage>),
}

impl<'a> FunctionWrites<'a> {
    pub(super) fn new(block: &Block, index: Option<&'a WriteIndex>) -> Self {
        #[cfg(test)]
        if REFERENCE_USAGE.with(std::cell::Cell::get) {
            return Self::Reference(crate::inline_temps::collect_usage(block));
        }
        if let Some(index) = index {
            crate::telemetry::count("normalize_write_indexed_functions", 1);
            return Self::Indexed(index, index.scopes[&(block as *const Block as usize)]);
        }
        let mut counts = FxHashMap::default();
        let mut statements = 0;
        collect_writes(block, &mut counts, &mut statements);
        crate::telemetry::count("normalize_write_direct_statements", statements);
        crate::telemetry::count("normalize_write_direct_functions", 1);
        Self::Direct(counts)
    }

    pub(super) fn for_function(&self, block: &Block) -> Self {
        // Normalization never changes statement destinations, structured block
        // ownership or closure occurrences. Its discarded children are Boolean
        // literals; every closure-bearing operand is moved intact. Thus the
        // initial interval counts remain exact while descendant expressions
        // are normalized. Aliases and selector mismatches use fresh snapshots.
        Self::new(block, match self { Self::Indexed(index, _) => Some(index), _ => None })
    }

    pub(super) fn single(&self, local: &RcLocal) -> bool {
        match self {
            Self::Indexed(index, interval) => index.locals.get(&local.stable_id())
                .is_some_and(|positions| positions.single(*interval)),
            Self::Direct(counts) => counts.get(&local.stable_id()) == Some(&1),
            #[cfg(test)]
            Self::Reference(usage) => usage.get(local).is_some_and(|usage| usage.writes == 1),
        }
    }
}

fn visit_blocks(statement: &Statement, visit: &mut impl FnMut(&parking_lot::Mutex<Block>) -> bool) -> bool {
    match statement {
        Statement::If(node) => visit(&node.then_block) && visit(&node.else_block),
        Statement::While(node) => visit(&node.block),
        Statement::Repeat(node) => visit(&node.block),
        Statement::NumericFor(node) => visit(&node.block),
        Statement::GenericFor(node) => visit(&node.block),
        _ => true,
    }
}

fn collect_writes(block: &Block, counts: &mut FxHashMap<u64, u8>, statements: &mut u64) {
    for statement in &block.0 {
        *statements += 1;
        statement.visit_local_writes(&mut |local| {
            let count = counts.entry(local.stable_id()).or_default();
            // Only the ==1 predicate is observable; duplicate write slots and
            // repeated shared-body occurrences still contribute individually.
            *count = (*count + 1).min(2);
            true
        });
        crate::inline_temps::collect_closures_in_statement(statement, &mut |closure| {
            collect_writes(&closure.function.lock().body, counts, statements);
        });
        visit_blocks(statement, &mut |block| {
            collect_writes(&block.lock(), counts, statements);
            true
        });
    }
}

#[cfg(test)]
thread_local! {
    pub(super) static REFERENCE_USAGE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

