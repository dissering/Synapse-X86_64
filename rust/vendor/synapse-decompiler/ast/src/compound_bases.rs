//! Compound assignment through a base that must be evaluated once.
//!
//! `t[i].k += e` compiles to one evaluation of `t[i]`, then a read of `k`,
//! `e`, the operator and the store. The lifter sees that register as a
//! temporary:
//!
//! ```lua
//! local v2 = textures[i]                -->  textures[i].OffsetStudsV += step
//! v2.OffsetStudsV += step
//! ```
//!
//! When a generated temporary is read by that one statement only, the compound
//! form evaluates the same things in the same order. The expanded form
//! `t[i].k = t[i].k + e` would evaluate `t[i]` twice, so the assignment carries
//! [`crate::Assign::compound`] and the formatter always prints `op=`.
//!
//! A local base is a snapshot too when the compound form reads it once: an
//! upvalue is loaded into a register, while a register local is used in place,
//! so it must be one no closure can rebind while `e` runs:
//!
//! ```lua
//! local v2 = counter                    -->  counter.DependentCount -= 1
//! v2.DependentCount -= 1                     (`counter` an upvalue here)
//! ```

use rustc_hash::FxHashMap;

use crate::{inline_temps::Usage, BinaryOperation, Block, LValue, RValue, RcLocal, Statement, Upvalue};

pub fn fold_compound_bases(block: &mut Block) {
    // The shape is rare; count usage only when some block contains it.
    if has_shape(block) {
        let usage = crate::inline_temps::collect_usage(block);
        fold_block(block, &usage, &[]);
    }
}

fn has_shape(block: &Block) -> bool {
    block.0.windows(2).any(|pair| shape(&pair[0], &pair[1]).is_some())
        || block.0.iter().any(|statement| {
            let mut found = false;
            crate::inline_temps::collect_closures_in_statement(statement, &mut |closure| {
                found = found || has_shape(&closure.function.lock().body);
            });
            found || match statement {
                Statement::If(r#if) => has_shape(&r#if.then_block.lock()) || has_shape(&r#if.else_block.lock()),
                Statement::While(r#while) => has_shape(&r#while.block.lock()),
                Statement::Repeat(repeat) => has_shape(&repeat.block.lock()),
                Statement::NumericFor(numeric_for) => has_shape(&numeric_for.block.lock()),
                Statement::GenericFor(generic_for) => has_shape(&generic_for.block.lock()),
                _ => false,
            }
        })
}

/// `upvalues` are those of the function `block` belongs to.
fn fold_block(block: &mut Block, usage: &FxHashMap<RcLocal, Usage>, upvalues: &[Upvalue]) {
    for statement in &mut block.0 {
        let mut functions = Vec::new();
        crate::inline_temps::collect_closures_in_statement(statement, &mut |closure| {
            functions.push((closure.function.clone(), closure.upvalues.clone()));
        });
        for (function, upvalues) in functions {
            fold_block(&mut function.lock().body, usage, &upvalues);
        }
        match statement {
            Statement::If(r#if) => {
                fold_block(&mut r#if.then_block.lock(), usage, upvalues);
                fold_block(&mut r#if.else_block.lock(), usage, upvalues);
            }
            Statement::While(r#while) => fold_block(&mut r#while.block.lock(), usage, upvalues),
            Statement::Repeat(repeat) => fold_block(&mut repeat.block.lock(), usage, upvalues),
            Statement::NumericFor(numeric_for) => fold_block(&mut numeric_for.block.lock(), usage, upvalues),
            Statement::GenericFor(generic_for) => fold_block(&mut generic_for.block.lock(), usage, upvalues),
            _ => {}
        }
    }
    let mut index = 0;
    while index + 1 < block.0.len() {
        if folds(&block.0[index], &block.0[index + 1], usage, upvalues) {
            let Statement::Assign(declaration) = block.0.remove(index) else { unreachable!() };
            let base = declaration.right.into_iter().next().unwrap();
            let Statement::Assign(update) = &mut block.0[index] else { unreachable!() };
            let (LValue::Index(target), RValue::Binary(binary)) = (&mut update.left[0], &mut update.right[0]) else {
                unreachable!()
            };
            let RValue::Index(read) = binary.left.as_mut() else { unreachable!() };
            *read.left = base.clone();
            *target.left = base;
            update.compound = true;
        } else {
            index += 1;
        }
    }
}

/// A generated, uncaptured temporary written once and read exactly twice,
/// in the shape of [`shape`]. A local base must be an upvalue of the function
/// or captured by no closure.
fn folds(declaration: &Statement, update: &Statement, usage: &FxHashMap<RcLocal, Usage>, upvalues: &[Upvalue]) -> bool {
    shape(declaration, update).is_some_and(|temporary| {
        usage.get(temporary).is_some_and(|usage| usage.reads == 2 && usage.writes == 1 && !usage.captured)
    }) && match declaration {
        Statement::Assign(declaration) => match &declaration.right[0] {
            RValue::Local(base) => {
                usage.get(base).is_none_or(|usage| !usage.captured)
                    || upvalues.iter().any(|upvalue| matches!(upvalue, Upvalue::Copy(local) | Upvalue::Ref(local) if local == base))
            }
            _ => true,
        },
        _ => false,
    }
}

/// `local t = <index, global or local>` followed by `t.k = t.k op e` with a
/// repeatable key, for a generated `t`.
fn shape<'a>(declaration: &'a Statement, update: &Statement) -> Option<&'a RcLocal> {
    let (Statement::Assign(declaration), Statement::Assign(update)) = (declaration, update) else { return None };
    let ([LValue::Local(temporary)], [RValue::Index(_) | RValue::Global(_) | RValue::Local(_)]) =
        (declaration.left.as_slice(), declaration.right.as_slice())
    else {
        return None;
    };
    let is_temporary = |value: &RValue| matches!(value, RValue::Local(local) if local == temporary);
    let matches = declaration.prefix && !declaration.parallel
        && !temporary.has_source_binding() && !temporary.preserve_binding()
        && !update.prefix && !update.parallel
        && matches!(
            (update.left.as_slice(), update.right.as_slice()),
            ([LValue::Index(target)], [RValue::Binary(binary)])
                if is_temporary(&target.left)
                    && matches!(target.right.as_ref(), RValue::Local(_) | RValue::Literal(_))
                    && compound_operation(binary.operation)
                    && matches!(binary.left.as_ref(), RValue::Index(read)
                        if is_temporary(&read.left) && read.right == target.right)
        );
    matches.then_some(temporary)
}

fn compound_operation(operation: BinaryOperation) -> bool {
    matches!(
        operation,
        BinaryOperation::Add
            | BinaryOperation::Sub
            | BinaryOperation::Mul
            | BinaryOperation::Div
            | BinaryOperation::IDiv
            | BinaryOperation::Mod
            | BinaryOperation::Pow
            | BinaryOperation::Concat
    )
}

