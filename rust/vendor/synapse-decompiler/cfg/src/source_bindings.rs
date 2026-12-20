//! Presentation constraints chosen while values are still SSA definitions.
//! No graph, evaluation order, capture group or close proof is changed here.
use ast::{LocalRw, RcLocal, Statement};
use rustc_hash::FxHashSet;

use crate::function::Function;

/// A selected value returned alongside a predicate derived from it deserves
/// its own result binding. Keep the parameter spelling for the incoming value.
/// This bounded rule deliberately leaves ordinary parameter updates alone.
pub fn preserve_conditional_results(function: &Function, captured: &FxHashSet<RcLocal>) {
    let _phase = ast::telemetry::Span::new("F_PRESERVE_BINDINGS");
    if function.graph().node_count() > 512 { return; }
    // Every select result requires a terminal If with exactly two tagged
    // outgoing edges. Refuse this common no-op before scanning local operands.
    if !function.blocks().any(|(node, block)| matches!(block.last(), Some(Statement::If(_)))
        && function.conditional_edges(node).is_some())
    {
        ast::telemetry::count("binding_preservation_no_branch", 1);
        return;
    }
    let mut locals = std::collections::BTreeSet::new();
    for (_, block) in function.blocks() {
        for statement in block.iter() {
            let mut collect = |local: &RcLocal| {
                locals.insert(local.stable_id());
                locals.len() <= 160
            };
            if !statement.visit_local_reads(&mut collect) || !statement.visit_local_writes(&mut collect) {
                return;
            }
        }
    }
    // Splitting can increase register pressure; retain headroom for the emitter.
    if locals.len() > 160 { return; }
    let (results, dropped) = crate::provenance::select_results(function, "binding_preservation");
    if dropped != 0 || results.is_empty() { return; }
    let mut observations = std::collections::BTreeMap::<u64, (usize, bool)>::new();
    for (_, block) in function.blocks() {
        for statement in block.iter() {
            statement.visit_local_reads(&mut |local| {
                observations.entry(local.stable_id()).or_default().0 += 1;
                true
            });
            if let Statement::Return(ret) = statement {
                for local in ret.values.iter().filter_map(|v| v.as_local()) {
                    observations.entry(local.stable_id()).or_default().1 = true;
                }
            }
        }
    }
    for result in results {
        let join = petgraph::stable_graph::NodeIndex::new(result.join);
        let Some(parameter) = function.edges_to_block(join)
            .flat_map(|(_, e)| &e.arguments).map(|(p, _)| p)
            .find(|p| p.stable_id() == result.binding) else { continue; };
        if captured.contains(parameter) || parameter.has_source_binding()
            || parameter.0.lock().4.parameter { continue; }
        // SSA identity makes observations in later dominated blocks refer to
        // this definition. A lone return or plain reassignment is insufficient.
        let (reads, returned) = observations.get(&parameter.stable_id()).copied().unwrap_or_default();
        if reads >= 2 && returned {
            let mut local = parameter.0.lock();
            local.4.conditional_result = true;
            // Normalizing one optional argument (e.g. index = #items) keeps
            // that argument's role. A new selected role is justified when
            // choosing between two distinct incoming parameter identities.
            local.4.separate_from_parameter = [result.then_value, result.else_value].iter()
                .all(|id| function.parameters.iter().any(|p| p.stable_id() == *id));
        }
    }
}


