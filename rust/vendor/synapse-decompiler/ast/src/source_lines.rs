//! Source-informed spacing where compiler line metadata survived rewriting.
//! Missing locations use formatter heuristics; line gaps cannot recover comments.
use crate::{RValue, Statement, Traverse};

#[derive(Clone, Copy, Default)]
pub struct SourceLines { first: u32, last: u32 }

impl SourceLines {
    pub fn at(line: u32) -> Self { Self { first: line, last: line } }
    pub fn of(lines: impl IntoIterator<Item = u32>) -> Self {
        let mut result = Self::default();
        for line in lines { result.merge(Self::at(line)); }
        result
    }
    pub fn known(self) -> bool { self.first != 0 }
    pub fn merge(&mut self, other: Self) {
        if !other.known() { return; }
        if !self.known() { *self = other; }
        else { self.first = self.first.min(other.first); self.last = self.last.max(other.last); }
    }
    pub fn overlaps(self, other: Self) -> bool {
        self.known() && other.known() && self.first <= other.last && other.first <= self.last
    }
    /// `self` without the lines above `start` (both known).
    pub fn starting_at(self, start: Self) -> Self {
        if !self.known() || !start.known() { return self; }
        Self { first: self.first.max(start.first), last: self.last.max(start.first) }
    }
    pub fn gap_after(self, previous: Self) -> Option<bool> {
        (self.known() && previous.known() && self.first >= previous.last)
            .then(|| self.first > previous.last.saturating_add(1))
    }
}

impl PartialEq for SourceLines { fn eq(&self, _: &Self) -> bool { true } }
impl Eq for SourceLines {}
impl std::fmt::Debug for SourceLines {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.write_str("SourceLines") }
}

/// Seed new syntax only. A pending multret call keeps its earlier CALL line.
pub fn seed_value(value: &mut RValue, lines: SourceLines) {
    if let Some(origin) = crate::node_origins::value_mut(value) {
        if !origin.1.known() { origin.1 = lines; }
    }
    value.visit_rvalues_mut(&mut |child| { seed_value(child, lines); true });
}

pub fn seed_statement(statement: &mut Statement, lines: SourceLines) {
    if let Some(origin) = crate::node_origins::statement_mut(statement) { origin.1 = lines; }
    statement.visit_lvalues_mut(&mut |left| {
        left.visit_rvalues_mut(&mut |value| { seed_value(value, lines); true })
    });
    statement.visit_rvalues_mut(&mut |value| { seed_value(value, lines); true });
}

pub fn statement(statement: &Statement) -> SourceLines {
    // Fresh control syntax has no reliable header/closing location. Its body
    // cannot establish where the surrounding source statement began or ended.
    if matches!(statement, Statement::If(_) | Statement::While(_) | Statement::Repeat(_)
        | Statement::NumericFor(_) | Statement::GenericFor(_)) { return SourceLines::default(); }
    let mut result = crate::node_origins::statement(statement).map_or(SourceLines::default(), |origin| origin.1);
    statement.visit_lvalues(&mut |left| left.visit_rvalues(&mut |item| { result.merge(value(item)); true }));
    statement.visit_rvalues(&mut |item| { result.merge(value(item)); true });
    result
}

/// The lines `item` and the values inside it carry.
pub fn value(item: &RValue) -> SourceLines {
    fn visit(item: &RValue, result: &mut SourceLines) {
        let origin = crate::node_origins::value(item).map_or(SourceLines::default(), |origin| origin.1);
        result.merge(origin);
        // A function starts where it is defined (its closure's line): the
        // copies Luau inlined into it keep their helpers' lines, above it.
        if let RValue::Closure(closure) = item { result.merge(closure.function.lock().source_lines.starting_at(origin)); }
        item.visit_rvalues(&mut |child| { visit(child, result); true });
    }
    let mut result = SourceLines::default();
    visit(item, &mut result);
    result
}

