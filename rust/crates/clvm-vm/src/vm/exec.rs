//! Instruction dispatch, mirroring the opcode switch of
//! `VM::runInterpreterLoop`.

use clvm_core::numeric::{floor_div, luau_mod};
use clvm_core::{GcRef, Instruction, Op, Value};

use crate::vm::{VmResult, VM};

impl VM<'_> {
    /// Read constant `idx` of a prototype (nil when out of range).
    fn constant(&self, proto: GcRef, idx: i32) -> Value {
        if idx < 0 {
            return Value::Nil;
        }
        self.state
            .proto(proto)
            .and_then(|p| p.k.get(idx as usize))
            .copied()
            .unwrap_or(Value::Nil)
    }

    /// Execute one decoded instruction.
    pub(crate) fn exec_instruction(
        &mut self,
        co: GcRef,
        proto: GcRef,
        ins: Instruction,
    ) -> VmResult<()> {
        let base = self.base(co);
        match ins.op {
            Op::Nop => {}

            Op::LoadNil => {
                if ins.b >= 0 {
                    for i in 0..=ins.b {
                        self.set(co, base + (ins.a + i).max(0) as usize, Value::Nil);
                    }
                }
            }

            Op::LoadBool => {
                self.set(co, base + ins.a.max(0) as usize, Value::Boolean(ins.b != 0));
                if ins.c != 0 {
                    if let Some(f) = self.frame_mut(co) {
                        f.pc += 1;
                    }
                }
            }

            Op::LoadK => {
                let v = self.constant(proto, ins.b);
                self.set(co, base + ins.a.max(0) as usize, v);
            }

            Op::LoadInt => {
                self.set(
                    co,
                    base + ins.a.max(0) as usize,
                    Value::Number(ins.b as f64),
                );
            }

            Op::Move => {
                let v = self.get(co, base + ins.b.max(0) as usize);
                self.set(co, base + ins.a.max(0) as usize, v);
            }

            Op::GetUpval => {
                let closure = self.frame(co).and_then(|f| f.closure);
                let uv = closure
                    .and_then(|c| self.state.closure(c))
                    .and_then(|c| c.upvals.get(ins.b.max(0) as usize))
                    .copied()
                    .flatten();
                let v = uv.map(|u| self.state.upval_get(u)).unwrap_or(Value::Nil);
                self.set(co, base + ins.a.max(0) as usize, v);
            }

            Op::SetUpval => {
                let closure = self.frame(co).and_then(|f| f.closure);
                let uv = closure
                    .and_then(|c| self.state.closure(c))
                    .and_then(|c| c.upvals.get(ins.b.max(0) as usize))
                    .copied()
                    .flatten();
                if let Some(uv) = uv {
                    let v = self.get(co, base + ins.a.max(0) as usize);
                    self.state.upval_set(uv, v);
                    self.state.write_barrier_val(uv, v);
                }
            }

            Op::CloseUpvals => {
                self.state.close_upvals(co, base + ins.a.max(0) as usize);
            }

            Op::GetGlobal => {
                let key = self.constant(proto, ins.b);
                let env = self
                    .frame(co)
                    .and_then(|f| f.closure)
                    .and_then(|c| self.state.closure(c))
                    .and_then(|c| c.env)
                    .unwrap_or_else(|| self.state.globals());
                let dest = base + ins.a.max(0) as usize;
                let saved_top = self.call_base_for_current_frame(co);
                let val = self.get_table_relay(co, Value::Table(env), key, dest, saved_top)?;
                let base = self.base(co);
                self.set(co, base + ins.a.max(0) as usize, val);
            }

            Op::SetGlobal => {
                let key = self.constant(proto, ins.b);
                let val = self.get(co, base + ins.a.max(0) as usize);
                let env = self
                    .frame(co)
                    .and_then(|f| f.closure)
                    .and_then(|c| self.state.closure(c))
                    .and_then(|c| c.env)
                    .unwrap_or_else(|| self.state.globals());
                let saved_top = self.call_base_for_current_frame(co);
                self.set_table_relay(co, Value::Table(env), key, val, saved_top)?;
            }

            Op::NewTable | Op::DupTable => {
                self.state.check_gc();
                let t = self
                    .state
                    .new_table(ins.b.max(0) as usize, ins.c.max(0) as usize);
                let base = self.base(co);
                self.set(co, base + ins.a.max(0) as usize, Value::Table(t));
            }

            Op::GetTable => {
                let obj = self.get(co, base + ins.b.max(0) as usize);
                let key = self.get(co, base + ins.c.max(0) as usize);
                if let Value::Table(t) = obj {
                    if let Value::Number(d) = key {
                        let arr_len = self.state.table(t).map_or(0, |t| t.array.len());
                        if d >= 1.0 && d <= arr_len as f64 {
                            let idx1 = d as usize;
                            if idx1 as f64 == d {
                                let v = self
                                    .state
                                    .table(t)
                                    .map_or(Value::Nil, |t| t.array[idx1 - 1]);
                                if !v.is_nil() {
                                    self.set(co, base + ins.a.max(0) as usize, v);
                                    return Ok(());
                                }
                            }
                        }
                    }
                }
                let dest = base + ins.a.max(0) as usize;
                let saved_top = self.call_base_for_current_frame(co);
                let res = self.get_table_relay(co, obj, key, dest, saved_top)?;
                let base = self.base(co);
                self.set(co, base + ins.a.max(0) as usize, res);
            }

            Op::SetTable => {
                let obj = self.get(co, base + ins.a.max(0) as usize);
                let key = self.get(co, base + ins.b.max(0) as usize);
                let val = self.get(co, base + ins.c.max(0) as usize);
                if let Value::Table(t) = obj {
                    let writable = self
                        .state
                        .table(t)
                        .is_some_and(|t| !t.frozen && !t.readonly);
                    if writable {
                        if let Value::Number(d) = key {
                            let arr_len = self.state.table(t).map_or(0, |t| t.array.len());
                            if d >= 1.0 && d <= arr_len as f64 {
                                let idx1 = d as usize;
                                if idx1 as f64 == d {
                                    let non_nil = self
                                        .state
                                        .table(t)
                                        .is_some_and(|t| !t.array[idx1 - 1].is_nil());
                                    if non_nil {
                                        if let Some(tab) = self.state.table_mut(t) {
                                            tab.array[idx1 - 1] = val;
                                        }
                                        self.state.write_barrier_val(t, val);
                                        return Ok(());
                                    }
                                }
                            }
                        }
                    }
                }
                let saved_top = self.call_base_for_current_frame(co);
                self.set_table_relay(co, obj, key, val, saved_top)?;
            }

            Op::GetField => {
                let obj = self.get(co, base + ins.b.max(0) as usize);
                let key = self.constant(proto, ins.c);
                let dest = base + ins.a.max(0) as usize;
                let saved_top = self.call_base_for_current_frame(co);
                let res = self.get_table_relay(co, obj, key, dest, saved_top)?;
                let base = self.base(co);
                self.set(co, base + ins.a.max(0) as usize, res);
            }

            Op::SetField => {
                let obj = self.get(co, base + ins.a.max(0) as usize);
                let key = self.constant(proto, ins.b);
                let val = self.get(co, base + ins.c.max(0) as usize);
                let saved_top = self.call_base_for_current_frame(co);
                self.set_table_relay(co, obj, key, val, saved_top)?;
            }

            Op::GetIndexInt => {
                let obj = self.get(co, base + ins.b.max(0) as usize);
                if let Value::Table(t) = obj {
                    if ins.c >= 1 {
                        let idx1 = ins.c as usize;
                        let arr_len = self.state.table(t).map_or(0, |t| t.array.len());
                        if idx1 <= arr_len {
                            let v = self
                                .state
                                .table(t)
                                .map_or(Value::Nil, |t| t.array[idx1 - 1]);
                            if !v.is_nil() {
                                self.set(co, base + ins.a.max(0) as usize, v);
                                return Ok(());
                            }
                        }
                    }
                }
                let key = Value::Number(ins.c as f64);
                let dest = base + ins.a.max(0) as usize;
                let saved_top = self.call_base_for_current_frame(co);
                let res = self.get_table_relay(co, obj, key, dest, saved_top)?;
                let base = self.base(co);
                self.set(co, base + ins.a.max(0) as usize, res);
            }

            Op::SetIndexInt => {
                let obj = self.get(co, base + ins.a.max(0) as usize);
                let val = self.get(co, base + ins.c.max(0) as usize);
                if let Value::Table(t) = obj {
                    let writable = self
                        .state
                        .table(t)
                        .is_some_and(|t| !t.frozen && !t.readonly);
                    if writable && ins.b >= 1 {
                        let idx1 = ins.b as usize;
                        let arr_len = self.state.table(t).map_or(0, |t| t.array.len());
                        let non_nil = self
                            .state
                            .table(t)
                            .is_some_and(|t| idx1 <= t.array.len() && !t.array[idx1 - 1].is_nil());
                        if idx1 <= arr_len && non_nil {
                            if let Some(tab) = self.state.table_mut(t) {
                                tab.array[idx1 - 1] = val;
                            }
                            self.state.write_barrier_val(t, val);
                            return Ok(());
                        }
                    }
                }
                let key = Value::Number(ins.b as f64);
                let saved_top = self.call_base_for_current_frame(co);
                self.set_table_relay(co, obj, key, val, saved_top)?;
            }

            Op::SetList => {
                let tab_val = self.get(co, base + ins.a.max(0) as usize);
                let Value::Table(t) = tab_val else {
                    return Ok(());
                };
                let list_start = base + (ins.a + 1).max(0) as usize;
                let count = if ins.b == 0 {
                    self.top(co).saturating_sub(list_start)
                } else {
                    ins.b.max(0) as usize
                };
                for i in 0..count {
                    let key = Value::Number(ins.c as f64 + i as f64);
                    let v = self.get(co, list_start + i);
                    self.state.table_set(t, key, v);
                    self.state.write_barrier_val(t, v);
                }
            }

            Op::Self_ => {
                let obj = self.get(co, base + ins.b.max(0) as usize);
                let key = self.constant(proto, ins.c);
                self.set(co, base + (ins.a + 1).max(0) as usize, obj);
                if let Value::String(s) = key {
                    self.co_mut(co).namecall_method = Some(s);
                }
                let nc_mm = self
                    .state
                    .tm_namecall
                    .map(|tm| self.state.get_metamethod(obj, tm))
                    .unwrap_or(Value::Nil);
                if !nc_mm.is_nil() && nc_mm.is_callable() {
                    let base = self.base(co);
                    self.set(co, base + ins.a.max(0) as usize, nc_mm);
                    return Ok(());
                }
                let dest = base + ins.a.max(0) as usize;
                let saved_top = self.call_base_for_current_frame(co);
                let meth = self.get_table_relay(co, obj, key, dest, saved_top)?;
                let base = self.base(co);
                self.set(co, base + ins.a.max(0) as usize, meth);
            }

            Op::Add | Op::Sub | Op::Mul | Op::Div | Op::IDiv | Op::Mod | Op::Pow => {
                let lhs = self.get(co, base + ins.b.max(0) as usize);
                let rhs = self.get(co, base + ins.c.max(0) as usize);
                if let (Value::Number(a), Value::Number(b)) = (lhs, rhs) {
                    let r = match ins.op {
                        Op::Add => a + b,
                        Op::Sub => a - b,
                        Op::Mul => a * b,
                        Op::Div => a / b,
                        Op::IDiv => floor_div(a, b),
                        Op::Mod => luau_mod(a, b),
                        Op::Pow => a.powf(b),
                        _ => 0.0,
                    };
                    self.set(co, base + ins.a.max(0) as usize, Value::Number(r));
                } else {
                    let dest = base + ins.a.max(0) as usize;
                    let saved_top = self.call_base_for_current_frame(co);
                    let res = self.eval_arith_relay(co, ins.op, lhs, rhs, dest, saved_top)?;
                    let base = self.base(co);
                    self.set(co, base + ins.a.max(0) as usize, res);
                }
            }

            Op::Unm => {
                let v = self.get(co, base + ins.b.max(0) as usize);
                if let Value::Number(n) = v {
                    self.set(co, base + ins.a.max(0) as usize, Value::Number(-n));
                } else {
                    let dest = base + ins.a.max(0) as usize;
                    let saved_top = self.call_base_for_current_frame(co);
                    let res = self.eval_unary_minus_relay(co, v, dest, saved_top)?;
                    let base = self.base(co);
                    self.set(co, base + ins.a.max(0) as usize, res);
                }
            }

            Op::Not => {
                let v = self.get(co, base + ins.b.max(0) as usize);
                self.set(
                    co,
                    base + ins.a.max(0) as usize,
                    Value::Boolean(!v.truthy()),
                );
            }

            Op::Len => {
                let v = self.get(co, base + ins.b.max(0) as usize);
                let dest = base + ins.a.max(0) as usize;
                let saved_top = self.call_base_for_current_frame(co);
                let res = self.get_length_relay(co, v, dest, saved_top)?;
                let base = self.base(co);
                self.set(co, base + ins.a.max(0) as usize, res);
            }

            Op::Concat => {
                let first = base + ins.b.max(0) as usize;
                let last = base + ins.c.max(0) as usize;
                let dest = base + ins.a.max(0) as usize;
                let saved_top = self.call_base_for_current_frame(co);
                let res = self.concat_range_relay(co, first, last, dest, saved_top)?;
                let base = self.base(co);
                self.set(co, base + ins.a.max(0) as usize, res);
            }

            Op::Eq | Op::Neq => {
                let lhs = self.get(co, base + ins.b.max(0) as usize);
                let rhs = self.get(co, base + ins.c.max(0) as usize);
                if let (Value::Number(a), Value::Number(b)) = (lhs, rhs) {
                    let eq = if ins.op == Op::Eq { a == b } else { a != b };
                    self.set(co, base + ins.a.max(0) as usize, Value::Boolean(eq));
                } else {
                    let dest = base + ins.a.max(0) as usize;
                    let saved_top = self.call_base_for_current_frame(co);
                    let invert = ins.op == Op::Neq;
                    let eq = self.equal_values_relay(co, lhs, rhs, dest, saved_top, invert)?;
                    let base = self.base(co);
                    self.set(co, base + ins.a.max(0) as usize, Value::Boolean(eq));
                }
            }

            Op::Lt | Op::Le | Op::Gt | Op::Ge => {
                let lhs = self.get(co, base + ins.b.max(0) as usize);
                let rhs = self.get(co, base + ins.c.max(0) as usize);
                if let (Value::Number(a), Value::Number(b)) = (lhs, rhs) {
                    let r = match ins.op {
                        Op::Lt => a < b,
                        Op::Le => a <= b,
                        Op::Gt => a > b,
                        Op::Ge => a >= b,
                        _ => false,
                    };
                    self.set(co, base + ins.a.max(0) as usize, Value::Boolean(r));
                } else {
                    let dest = base + ins.a.max(0) as usize;
                    let saved_top = self.call_base_for_current_frame(co);
                    let res = match ins.op {
                        Op::Lt => self.less_than_relay(co, lhs, rhs, dest, saved_top)?,
                        Op::Le => self.less_equal_relay(co, lhs, rhs, dest, saved_top)?,
                        Op::Gt => self.less_than_relay(co, rhs, lhs, dest, saved_top)?,
                        Op::Ge => self.less_equal_relay(co, rhs, lhs, dest, saved_top)?,
                        _ => false,
                    };
                    let base = self.base(co);
                    self.set(co, base + ins.a.max(0) as usize, Value::Boolean(res));
                }
            }

            Op::Jmp => {
                if let Some(f) = self.frame_mut(co) {
                    f.pc += ins.b;
                }
            }

            Op::JmpFalse | Op::JmpTrue | Op::JmpNil => {
                let v = self.get(co, base + ins.a.max(0) as usize);
                let take = match ins.op {
                    Op::JmpFalse => !v.truthy(),
                    Op::JmpTrue => v.truthy(),
                    _ => v.is_nil(),
                };
                if take {
                    if let Some(f) = self.frame_mut(co) {
                        f.pc += ins.b;
                    }
                }
            }

            Op::AndTest => {
                let v = self.get(co, base + ins.b.max(0) as usize);
                if !v.truthy() {
                    self.set(co, base + ins.a.max(0) as usize, v);
                    if let Some(f) = self.frame_mut(co) {
                        f.pc += ins.c;
                    }
                }
            }

            Op::OrTest => {
                let v = self.get(co, base + ins.b.max(0) as usize);
                if v.truthy() {
                    self.set(co, base + ins.a.max(0) as usize, v);
                    if let Some(f) = self.frame_mut(co) {
                        f.pc += ins.c;
                    }
                }
            }

            Op::Call | Op::TailCall => {
                let callee_abs = base + ins.a.max(0) as usize;
                let nargs = if ins.b == 0 {
                    self.top(co).saturating_sub(callee_abs + 1) as i32
                } else {
                    ins.b - 1
                };
                let num_wanted = if ins.c == 0 { -1 } else { ins.c - 1 };
                self.prepare_or_invoke_call(
                    co,
                    callee_abs,
                    nargs,
                    callee_abs,
                    num_wanted,
                    ins.op == Op::TailCall,
                )?;
            }

            Op::Return => {
                let ret_src = base + ins.a.max(0) as usize;
                let ret_count = if ins.b == 0 {
                    self.top(co).saturating_sub(ret_src)
                } else {
                    ins.b.max(1) as usize - 1
                };
                self.finish_frame_return(co, ret_src, ret_count);
            }

            Op::Vararg => {
                let dst = base + ins.a.max(0) as usize;
                let n = self.frame(co).map_or(0, |f| f.varargs.len());
                if ins.b == 0 {
                    self.ensure(co, dst + n + 4);
                    for i in 0..n {
                        let v = self
                            .frame(co)
                            .and_then(|f| f.varargs.get(i))
                            .copied()
                            .unwrap_or(Value::Nil);
                        self.set(co, dst + i, v);
                    }
                    self.set_top(co, dst + n);
                } else {
                    let wanted = (ins.b - 1).max(0) as usize;
                    self.ensure(co, dst + wanted + 4);
                    for i in 0..wanted {
                        let v = self
                            .frame(co)
                            .and_then(|f| f.varargs.get(i))
                            .copied()
                            .unwrap_or(Value::Nil);
                        self.set(co, dst + i, v);
                    }
                }
            }

            Op::Closure => {
                self.state.check_gc();
                let child = self
                    .state
                    .proto(proto)
                    .and_then(|p| p.protos.get(ins.b.max(0) as usize))
                    .copied();
                let Some(child) = child else {
                    return self.raise(Some(co), "invalid child prototype", 1);
                };
                let env = self
                    .frame(co)
                    .and_then(|f| f.closure)
                    .and_then(|c| self.state.closure(c))
                    .and_then(|c| c.env);
                let new_cl = self.state.new_closure(Some(child), env);
                let descs = self
                    .state
                    .proto(child)
                    .map(|p| p.upvals.clone())
                    .unwrap_or_default();
                for (i, ud) in descs.iter().enumerate() {
                    let captured = if ud.in_stack {
                        Some(
                            self.state
                                .capture_upval(co, base + ud.index.max(0) as usize),
                        )
                    } else {
                        self.frame(co)
                            .and_then(|f| f.closure)
                            .and_then(|c| self.state.closure(c))
                            .and_then(|c| c.upvals.get(ud.index.max(0) as usize))
                            .copied()
                            .flatten()
                    };
                    if let Some(uv) = captured {
                        if let Some(cl) = self.state.closure_mut(new_cl) {
                            if i < cl.upvals.len() {
                                cl.upvals[i] = Some(uv);
                            }
                        }
                        self.state.write_barrier(new_cl, uv);
                    }
                }
                let base = self.base(co);
                self.set(co, base + ins.a.max(0) as usize, Value::Closure(new_cl));
            }

            Op::ForPrep => {
                let ctrl = base + ins.a.max(0) as usize;
                let init_val = match self.try_coerce_number(self.get(co, ctrl)) {
                    Some(n) => n,
                    None => return self.raise(Some(co), "'for' initial value must be a number", 1),
                };
                let limit_val = match self.try_coerce_number(self.get(co, ctrl + 1)) {
                    Some(n) => n,
                    None => return self.raise(Some(co), "'for' limit must be a number", 1),
                };
                let step_val = match self.try_coerce_number(self.get(co, ctrl + 2)) {
                    Some(n) => n,
                    None => return self.raise(Some(co), "'for' step must be a number", 1),
                };
                if step_val == 0.0 {
                    return self.raise(Some(co), "'for' step is zero", 1);
                }
                self.set(co, ctrl, Value::Number(init_val));
                self.set(co, ctrl + 1, Value::Number(limit_val));
                self.set(co, ctrl + 2, Value::Number(step_val));
                if (step_val > 0.0 && init_val > limit_val)
                    || (step_val < 0.0 && init_val < limit_val)
                {
                    if let Some(f) = self.frame_mut(co) {
                        f.pc += ins.b;
                    }
                } else {
                    self.set(co, ctrl + 3, Value::Number(init_val));
                }
            }

            Op::ForLoop => {
                let ctrl = base + ins.a.max(0) as usize;
                let idx = match self.get(co, ctrl) {
                    Value::Number(n) => n,
                    _ => 0.0,
                };
                let limit = match self.get(co, ctrl + 1) {
                    Value::Number(n) => n,
                    _ => 0.0,
                };
                let step = match self.get(co, ctrl + 2) {
                    Value::Number(n) => n,
                    _ => 0.0,
                };
                let next_idx = idx + step;
                if (step > 0.0 && next_idx <= limit) || (step < 0.0 && next_idx >= limit) {
                    self.set(co, ctrl, Value::Number(next_idx));
                    self.set(co, ctrl + 3, Value::Number(next_idx));
                    if let Some(f) = self.frame_mut(co) {
                        f.pc += ins.b;
                    }
                }
            }

            Op::TForCall => {
                let ctrl = base + ins.a.max(0) as usize;
                let n_vars = ins.c;
                let gen = self.get(co, ctrl);
                if !gen.is_callable() {
                    let iter_mm = self
                        .state
                        .tm_iter
                        .map(|tm| self.state.get_metamethod(gen, tm))
                        .unwrap_or(Value::Nil);
                    if !iter_mm.is_nil() {
                        let saved_top = self.call_base_for_current_frame(co);
                        self.resolve_iter_relay(co, iter_mm, gen, ctrl, n_vars, saved_top)?;
                        return Ok(());
                    } else if let Value::Table(t) = gen {
                        let cur_key = self.get(co, ctrl + 2);
                        let pair = self.state.table(t).and_then(|t| t.next_key(cur_key));
                        self.ensure(co, ctrl + 3 + n_vars.max(0) as usize + 4);
                        if let Some((next_k, next_v)) = pair {
                            self.set(co, ctrl + 3, next_k);
                            if n_vars >= 2 {
                                self.set(co, ctrl + 4, next_v);
                            }
                            for k in 2..n_vars {
                                self.set(co, ctrl + 3 + k as usize, Value::Nil);
                            }
                        } else {
                            for k in 0..n_vars {
                                self.set(co, ctrl + 3 + k as usize, Value::Nil);
                            }
                        }
                        return Ok(());
                    }
                }
                let call_slot = ctrl + 3;
                self.ensure(co, call_slot + n_vars.max(0) as usize + 8);
                let g = self.get(co, ctrl);
                let s = self.get(co, ctrl + 1);
                let c = self.get(co, ctrl + 2);
                self.set(co, call_slot, g);
                self.set(co, call_slot + 1, s);
                self.set(co, call_slot + 2, c);
                self.prepare_or_invoke_call(co, call_slot, 2, call_slot, n_vars, false)?;
            }

            Op::TForLoop => {
                let ctrl = base + ins.a.max(0) as usize;
                let first_res = self.get(co, ctrl + 3);
                if !first_res.is_nil() {
                    self.set(co, ctrl + 2, first_res);
                    if let Some(f) = self.frame_mut(co) {
                        f.pc += ins.b;
                    }
                }
            }
        }
        Ok(())
    }
}
