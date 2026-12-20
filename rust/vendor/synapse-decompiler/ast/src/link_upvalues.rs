//! Link closure inputs in lexical order. Constructor captures are rewritten
//! before entering their function, so each incoming local maps directly to its
//! final cell rather than requiring a rewrite of every descendant afterwards.

use by_address::ByAddress;
use parking_lot::Mutex;
use rustc_hash::FxHashMap;
use triomphe::Arc;

use crate::{Block, Function, LocalRw, RValue, RcLocal, Statement, Traverse, Upvalue};

/// The locals each lifted function reads its upvalues through, by slot.
pub type Inputs = FxHashMap<ByAddress<Arc<Mutex<Function>>>, Vec<RcLocal>>;

pub fn link_upvalues(body: &mut Block, upvalues: &mut Inputs) {
    link_block(body, upvalues, &FxHashMap::default(), &mut FxHashMap::default());
}

/// [`link_upvalues`] for the function literals a function kept aside, Luau
/// having inlined every call of them ([`Function::orphans`]): their captures
/// are locals of that function, as `locals` renames them, and their bodies
/// read them.
pub fn link_orphans(orphans: &mut [(RcLocal, crate::Closure)], upvalues: &mut Inputs) {
    link_orphan_list(orphans, upvalues, &FxHashMap::default(), &mut FxHashMap::default());
}

fn link_orphan_list(
    orphans: &mut [(RcLocal, crate::Closure)],
    upvalues: &mut Inputs,
    locals: &FxHashMap<RcLocal, RcLocal>,
    linked: &mut Linked,
) {
    for (_, closure) in orphans {
        for capture in &mut closure.upvalues {
            let (Upvalue::Copy(local) | Upvalue::Ref(local)) = capture;
            replace(local, locals);
        }
        // Its body may read the function's own inputs: those Luau's inlining
        // gave it in place of its captures.
        link_closure(closure, upvalues, locals, linked);
    }
}

/// The captures each function body was linked to, by function.
type Linked = FxHashMap<ByAddress<Arc<Mutex<Function>>>, Vec<RcLocal>>;

fn link_block(body: &mut Block, upvalues: &mut Inputs, locals: &FxHashMap<RcLocal, RcLocal>, linked: &mut Linked) {
    for statement in &mut body.0 {
        if !locals.is_empty() {
            statement.visit_local_reads_mut(&mut |local| {
                replace(local, locals);
                true
            });
            statement.visit_local_writes_mut(&mut |local| {
                replace(local, locals);
                true
            });
        }
        statement.traverse_rvalues(&mut |value| {
            if let RValue::Closure(closure) = value {
                let captures = closure.upvalues.iter().map(|capture| {
                    let (Upvalue::Copy(local) | Upvalue::Ref(local)) = capture;
                    local.clone()
                }).collect::<Vec<_>>();
                if let Some(first) = linked.get(&closure.function) && *first != captures {
                    // Copies of one statement share their closure's body
                    // (the structurer copied a tail into several arms). This
                    // copy captures other locals (each copy of a cell its own,
                    // `restructure` `copied_cell_renames`), but the body was
                    // linked to the first copy's: it gets a body of its own.
                    let renames = first.iter().zip(&captures)
                        .filter(|(first, capture)| first != capture)
                        .map(|(first, capture)| (first.clone(), capture.clone()))
                        .collect::<FxHashMap<_, _>>();
                    let clone = ByAddress(crate::materialize_value_captures::clone_function_tree(
                        &closure.function.0, &mut FxHashMap::default()));
                    crate::replace_locals::replace_locals(&mut clone.lock().body, &renames);
                    if let Some(inputs) = upvalues.get(&closure.function).cloned() {
                        upvalues.insert(clone.clone(), inputs);
                    }
                    linked.insert(clone.clone(), captures);
                    closure.function = clone;
                    return;
                }
                linked.insert(closure.function.clone(), captures);
                link_closure(closure, upvalues, &FxHashMap::default(), linked);
            }
        });
        visit_blocks(statement, |block| link_block(block, upvalues, locals, linked));
    }
}

/// Links the body of `closure`'s function to its captures (and to `outer`,
/// renames of locals around it the body reads), and the literals it kept
/// aside to its locals.
fn link_closure(closure: &mut crate::Closure, upvalues: &mut Inputs, outer: &FxHashMap<RcLocal, RcLocal>, linked: &mut Linked) {
    // A function the lifter wrote itself, already in source form, has no
    // bytecode inputs.
    let inputs = upvalues.get(&closure.function).map_or(&[][..], Vec::as_slice);
    let mut locals: FxHashMap<RcLocal, RcLocal> = inputs.iter().zip(&closure.upvalues).map(|(old, capture)| {
        let (Upvalue::Copy(new) | Upvalue::Ref(new)) = capture;
        (old.clone(), new.clone())
    }).collect();
    for (old, new) in outer {
        locals.entry(old.clone()).or_insert_with(|| new.clone());
    }
    link_block(&mut closure.function.lock().body, upvalues, &locals, linked);
    let mut orphans = std::mem::take(&mut closure.function.lock().orphans);
    link_orphan_list(&mut orphans, upvalues, &locals, linked);
    closure.function.lock().orphans = orphans;
}

fn replace(local: &mut RcLocal, locals: &FxHashMap<RcLocal, RcLocal>) {
    if let Some(new) = locals.get(local) {
        new.inherit_source_bindings(local);
        *local = new.clone();
    }
}

fn visit_blocks(statement: &mut Statement, mut visit: impl FnMut(&mut Block)) {
    match statement {
        Statement::If(value) => {
            visit(&mut value.then_block.lock());
            visit(&mut value.else_block.lock());
        }
        Statement::While(value) => visit(&mut value.block.lock()),
        Statement::Repeat(value) => visit(&mut value.block.lock()),
        Statement::NumericFor(value) => visit(&mut value.block.lock()),
        Statement::GenericFor(value) => visit(&mut value.block.lock()),
        _ => {}
    }
}

