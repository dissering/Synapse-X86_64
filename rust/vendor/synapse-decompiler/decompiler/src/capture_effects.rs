//! Prove immutable incoming cells from VAL roots and UPVAL forwarding.
//! REF captures, external root cells, missing sites and uncertain graphs refuse.
use std::collections::VecDeque;

use crate::{
    deserializer::{chunk::Chunk, constant::Constant},
    instruction::Instruction,
    op_code::OpCode,
};

#[derive(Debug, Default)]
pub(crate) struct CaptureEffects {
    pub readonly: Vec<Vec<bool>>,
    /// Per prototype and upvalue slot: whether it or a closure it passes the
    /// slot on to (UPVAL) assigns it. Empty when the analysis refused.
    pub written: Vec<Vec<bool>>,
    pub refusal: Option<&'static str>,
}

impl CaptureEffects {
    pub fn build(chunk: &Chunk) -> Self {
        match analyze(chunk) {
            Ok((readonly, written)) => Self {
                readonly,
                written,
                refusal: None,
            },
            Err(reason) => Self {
                readonly: Vec::new(),
                written: Vec::new(),
                refusal: Some(reason),
            },
        }
    }

    pub fn report(&self) -> serde_json::Value {
        let rows = self
            .readonly
            .iter()
            .enumerate()
            .filter_map(|(prototype, values)| {
                let slots = values
                    .iter()
                    .enumerate()
                    .filter_map(|(slot, &readonly)| readonly.then_some(slot))
                    .collect::<Vec<_>>();
                (!slots.is_empty())
                    .then(|| serde_json::json!({"prototype": prototype, "slots": slots}))
            })
            .collect::<Vec<_>>();
        serde_json::json!({"schema_version": 1, "model": "luau-v9-val-upval-immutability-v1",
            "status": if self.refusal.is_some() { "refused" } else { "complete" },
            "refusal": self.refusal, "readonly_slots": rows,
            "analyzed_slots": if self.refusal.is_none() { Some(self.readonly.iter().map(Vec::len).sum::<usize>()) } else { None },
            "limits": {"prototypes": 50000, "slots": 200000, "instructions": 1000000, "capture_edges": 200000},
            "scope": "Incoming values rooted in VAL at every constructor, or UPVAL from proven immutable slots; no own/forwarded SETUPVAL. REF roots and external root slots remain unknown. This does not certify table contents, callee purity, ownership or source binding. SSA exceptions use only this construction's incoming-group numeric IDs; no extra AST owners or cross-pass proof inheritance."})
    }
}

#[cfg(test)]
fn compute(chunk: &Chunk) -> Result<Vec<Vec<bool>>, &'static str> {
    analyze(chunk).map(|(readonly, _)| readonly)
}

/// Per prototype and slot: readonly incoming cells and assigned slots.
type SlotTables = (Vec<Vec<bool>>, Vec<Vec<bool>>);

fn analyze(chunk: &Chunk) -> Result<SlotTables, &'static str> {
    if chunk.version != 9 {
        return Err("unsupported bytecode version");
    }
    if chunk.functions.len() > 50_000 || chunk.main >= chunk.functions.len() {
        return Err("prototype budget or root");
    }
    let mut offsets = vec![0usize];
    let mut instructions = 0usize;
    for function in &chunk.functions {
        let count = offsets.last().unwrap() + usize::from(function.num_upvalues);
        instructions = instructions
            .checked_add(function.instructions.len())
            .ok_or("instruction budget")?;
        if count > 200_000 || instructions > 1_000_000 {
            return Err("slot/instruction budget");
        }
        offsets.push(count);
    }
    let total = *offsets.last().unwrap();
    let mut writes = vec![false; total];
    let mut blocked = vec![false; total];
    let mut incoming = vec![0usize; total];
    let mut pending = vec![0usize; total];
    let mut children = vec![Vec::<usize>::new(); total];
    let mut parents = vec![Vec::<usize>::new(); total];
    let mut captures = 0usize;
    for slot in offsets[chunk.main]..offsets[chunk.main + 1] {
        blocked[slot] = true;
    }
    for (parent_id, parent) in chunk.functions.iter().enumerate() {
        let mut pc = 0;
        while pc < parent.instructions.len() {
            match parent.instructions[pc] {
                Instruction::BC {
                    op_code: OpCode::LOP_SETUPVAL,
                    b,
                    ..
                } => {
                    if b >= parent.num_upvalues {
                        return Err("invalid write slot");
                    }
                    writes[offsets[parent_id] + usize::from(b)] = true;
                }
                Instruction::BC {
                    op_code: OpCode::LOP_CAPTURE,
                    ..
                } => return Err("orphan capture"),
                Instruction::AD {
                    op_code: op @ (OpCode::LOP_NEWCLOSURE | OpCode::LOP_DUPCLOSURE),
                    d,
                    ..
                } => {
                    let index = usize::try_from(d).map_err(|_| "negative constructor index")?;
                    let child_id = if op == OpCode::LOP_NEWCLOSURE {
                        *parent.functions.get(index).ok_or("child index")?
                    } else {
                        match parent.constants.get(index) {
                            Some(Constant::Closure(id)) => *id,
                            _ => return Err("closure constant"),
                        }
                    };
                    let child = chunk.functions.get(child_id).ok_or("child prototype")?;
                    for ordinal in 0..usize::from(child.num_upvalues) {
                        captures += 1;
                        if captures > 200_000 {
                            return Err("capture edge budget");
                        }
                        let Instruction::BC {
                            op_code: OpCode::LOP_CAPTURE,
                            a,
                            b,
                            ..
                        } = *parent
                            .instructions
                            .get(pc + 1 + ordinal)
                            .ok_or("truncated captures")?
                        else {
                            return Err("missing capture");
                        };
                        let target = offsets[child_id] + ordinal;
                        incoming[target] += 1;
                        match a {
                            0 | 1 => {
                                if b >= parent.max_stack_size {
                                    return Err("capture register");
                                }
                                // A REF can share a parent/sibling mutable cell.
                                // VAL owns a fresh copied cell, even if its source
                                // register or referenced table changes later.
                                blocked[target] |= a == 1;
                            }
                            2 => {
                                if b >= parent.num_upvalues {
                                    return Err("capture upvalue slot");
                                }
                                let source = offsets[parent_id] + usize::from(b);
                                children[source].push(target);
                                parents[target].push(source);
                                pending[target] += 1;
                            }
                            _ => return Err("unknown capture mode"),
                        }
                    }
                    pc += usize::from(child.num_upvalues);
                }
                _ => {}
            }
            pc += 1;
        }
    }
    // A descendant SETUPVAL also writes each UPVAL ancestor cell. VAL/REF
    // edges do not alias an incoming parent upvalue through this relation.
    let mut queue: VecDeque<_> = writes
        .iter()
        .enumerate()
        .filter_map(|(id, &v)| v.then_some(id))
        .collect();
    while let Some(child) = queue.pop_front() {
        for &parent in &parents[child] {
            if !writes[parent] {
                writes[parent] = true;
                queue.push_back(parent);
            }
        }
    }
    let mut readonly = vec![false; total];
    for id in 0..total {
        if incoming[id] != 0 && pending[id] == 0 && !blocked[id] && !writes[id] {
            readonly[id] = true;
            queue.push_back(id);
        }
    }
    // AND over every static constructor, seeded only by copied cells. Cycles
    // without an established immutable root remain unknown rather than assume
    // their own conclusion. Each edge is processed at most once per worklist.
    while let Some(parent) = queue.pop_front() {
        for &child in &children[parent] {
            pending[child] -= 1;
            if pending[child] == 0 && !blocked[child] && !writes[child] && !readonly[child] {
                readonly[child] = true;
                queue.push_back(child);
            }
        }
    }
    let per_prototype = |slots: &[bool]| offsets.windows(2).map(|range| slots[range[0]..range[1]].to_vec()).collect();
    Ok((per_prototype(&readonly), per_prototype(&writes)))
}

