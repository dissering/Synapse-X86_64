//! Explicit local introductions by emitter passes, separate from input ancestry.
//! Numeric identity is serialized as the same bN key used by the emission map.
//! Records contain no RcLocal owners and confer no source/effect/lifetime proof.
use serde::Serialize;

use crate::RcLocal;

pub const RECORD_LIMIT: usize = 4096;

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    ScalarSelectResult,
    ShortCircuitResult,
    EvaluationSnapshot,
    ConstructorPropertyValue,
    ConstructorInitializerSnapshot,
    VectorConstructor,
}

#[derive(Clone, Debug, Serialize)]
pub struct Record {
    pub binding_id: String,
    pub role: Role,
}

#[derive(Clone, Default, Debug, Serialize)]
pub struct Ledger {
    pub records: Vec<Record>,
    pub omitted_records: usize,
}

#[derive(Debug, Serialize)]
pub struct Pass {
    pub pass: &'static str,
    pub rewrite_model: &'static str,
    pub introduced_locals: usize,
    #[serde(flatten)]
    pub ledger: Ledger,
}

impl Ledger {
    pub fn record(&mut self, local: &RcLocal, role: Role) {
        if self.records.len() == RECORD_LIMIT {
            self.omitted_records += 1;
        } else {
            self.records.push(Record { binding_id: format!("b{}", local.stable_id()), role });
        }
    }

    /// Commit only a successful rewrite attempt. A discarded attempt's ledger
    /// must not be appended, even though it consumed monotonically assigned IDs.
    pub fn append(&mut self, other: Self) {
        let available = RECORD_LIMIT.saturating_sub(self.records.len());
        self.omitted_records += other.omitted_records + other.records.len().saturating_sub(available);
        self.records.extend(other.records.into_iter().take(available));
    }
}

