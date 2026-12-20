//! Exact aggregate of RcLocal::source_bindings_compatible for a class.
//! Metadata is immutable between lift_params and apply_local_map. Empty debug
//! evidence is a wildcard; distinct nonempty sequences conflict. Role conflicts
//! exclude identity pairs, including a local carrying both role flags.
use ast::{BindingOrigin, RcLocal, SourceBinding};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Identities {
    #[default]
    Empty,
    One(u64),
    Many,
}

impl Identities {
    fn add(&mut self, local: &RcLocal) {
        self.merge(Self::One(local.stable_id()));
    }

    fn merge(&mut self, other: Self) {
        match self {
            Self::Empty => *self = other,
            Self::One(previous) if matches!(other, Self::Many)
                || matches!(other, Self::One(next) if *previous != next) => *self = Self::Many,
            _ => {}
        }
    }

    fn has_distinct_pair(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Empty, _) | (_, Self::Empty) => false,
            (Self::One(a), Self::One(b)) => a != b,
            _ => true,
        }
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
enum DebugBindings {
    #[default]
    Empty,
    Uniform(Vec<SourceBinding>),
    Mixed,
}

impl DebugBindings {
    fn merge(&mut self, other: Self) {
        match self {
            Self::Empty => *self = other,
            Self::Uniform(previous) if matches!(&other, Self::Mixed)
                || matches!(&other, Self::Uniform(next) if previous.as_slice() != next.as_slice()) => *self = Self::Mixed,
            _ => {}
        }
    }

    fn add(&mut self, bindings: &[SourceBinding]) {
        if matches!(self, Self::Mixed) { return; }
        let mut recorded = bindings.iter().filter(|binding|
            matches!(binding.origin, BindingOrigin::DebugLocal { .. })).peekable();
        if recorded.peek().is_none() { return; }
        match self {
            Self::Empty => *self = Self::Uniform(recorded.cloned().collect()),
            Self::Uniform(previous) if !previous.iter().eq(recorded) => *self = Self::Mixed,
            _ => {}
        }
    }

    fn compatible(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Empty, _) | (_, Self::Empty) => true,
            (Self::Uniform(a), Self::Uniform(b)) => a == b,
            _ => false,
        }
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct BindingSummary {
    parameters: Identities,
    separate: Identities,
    debug: DebugBindings,
}

impl BindingSummary {
    pub(super) fn from_locals<'a>(locals: impl Iterator<Item = &'a RcLocal>) -> Self {
        let mut result = Self::default();
        for local in locals {
            result.add_local(local);
        }
        result
    }

    pub(super) fn add_local(&mut self, local: &RcLocal) {
        #[cfg(test)]
        SUMMARY_LOCAL_VISITS.with(|visits| visits.set(visits.get() + 1));
        let metadata = local.0.lock();
        if metadata.4.parameter { self.parameters.add(local); }
        if metadata.4.separate_from_parameter { self.separate.add(local); }
        self.debug.add(&metadata.2);
    }

    /// Exact union for immutable metadata. This joins aggregate states rather
    /// than rereading either class's members; repeated identities remain One.
    pub(super) fn merge(&mut self, other: Self) {
        self.parameters.merge(other.parameters);
        self.separate.merge(other.separate);
        self.debug.merge(other.debug);
    }

    pub(super) fn compatible(&self, other: &Self) -> bool {
        !self.parameters.has_distinct_pair(&other.separate)
            && !other.parameters.has_distinct_pair(&self.separate)
            && self.debug.compatible(&other.debug)
    }
}

#[cfg(test)]
thread_local! { pub(super) static SUMMARY_LOCAL_VISITS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) }; }

