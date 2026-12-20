//! Bounded producer events for reconstructed calls. Diagnostic only: IDs do not
//! participate in AST equality, naming, ownership, matching or semantic proofs.
use std::{cell::RefCell, collections::BTreeMap, marker::PhantomData, rc::Rc};
use serde::Serialize;

pub const EVENT_LIMIT: usize = 4096;
pub const CALLEE_LIMIT: usize = 50_000;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind { StatementDeinline, ExpressionDeinline, ArithmeticDeinline, TerminalSynthesis }

impl Kind {
    /// A de-inliner's equivalent call, as opposed to a call to a helper
    /// Tovek synthesized from duplicated regions.
    pub fn is_inference(self) -> bool {
        self != Kind::TerminalSynthesis
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Event {
    pub event_id: u32,
    pub producer: Kind,
    pub callee_binding_at_creation: String,
    pub callee_prototype: Option<usize>,
    /// Equivalent output structure, never a certificate of an original call.
    pub evidence: &'static str,
}

#[derive(Default, Debug, Serialize)]
pub struct Report {
    pub events: Vec<Event>,
    pub omitted_events: usize,
    pub omitted_callee_registrations: usize,
}

#[derive(Default)]
struct State {
    report: Report,
    callees: BTreeMap<u64, Option<usize>>,
}
thread_local! { static STATE: RefCell<Option<State>> = const { RefCell::new(None) }; }

/// Restore the calling worker on success, nested calls and panic recovery.
pub struct Scope(Option<State>, PhantomData<Rc<()>>);
pub fn enter(enabled: bool) -> Scope {
    Scope(STATE.with(|s| s.replace(enabled.then(State::default))), PhantomData)
}
pub(crate) fn enabled() -> bool { STATE.with(|state| state.borrow().is_some()) }
impl Scope {
    pub fn take_report(self) -> Report {
        STATE.with(|s| s.borrow_mut().as_mut().map(|s| std::mem::take(&mut s.report)).unwrap_or_default())
    }
}
impl Drop for Scope {
    fn drop(&mut self) { STATE.with(|s| { s.replace(self.0.take()); }); }
}

/// Whether this decompilation records call provenance.
pub(crate) fn active() -> bool {
    STATE.with(|s| s.borrow().is_some())
}

pub(crate) fn register_callee(binding: u64, prototype: Option<usize>) {
    STATE.with(|s| {
        let mut state = s.borrow_mut();
        let Some(state) = state.as_mut() else { return; };
        if let Some(old) = state.callees.get_mut(&binding) {
            if *old != prototype { *old = None; }
        } else if state.callees.len() < CALLEE_LIMIT {
            state.callees.insert(binding, prototype);
        } else {
            state.report.omitted_callee_registrations += 1;
        }
    });
}

pub(crate) fn record(producer: Kind, binding: u64) -> u32 {
    STATE.with(|s| {
        let mut state = s.borrow_mut();
        let Some(state) = state.as_mut() else { return 0; };
        if state.report.events.len() == EVENT_LIMIT {
            state.report.omitted_events += 1;
            return 0;
        }
        let event_id = state.report.events.len() as u32 + 1;
        state.report.events.push(Event {
            event_id, producer, callee_binding_at_creation: format!("b{binding}"),
            callee_prototype: if producer == Kind::TerminalSynthesis { None }
                else { state.callees.get(&binding).copied().flatten() },
            evidence: if producer == Kind::TerminalSynthesis { "synthesis" } else { "equivalent_call_inference" },
        });
        event_id
    })
}

