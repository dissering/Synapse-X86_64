//! Relay continuations: yield-safe nested metamethod and debug-hook calls,
//! mirroring the relay methods of `VM` in `vm.cpp`.

use clvm_core::{CallFrame, GcRef, RelayKind, Value};

use crate::vm::ops::{floor_div, luau_mod, vector_property};
use crate::vm::{VmResult, MAX_META_CHAIN, VM};

/// How a relayed operation finished.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RelayOutcome {
    /// The operation completed and wrote its result.
    Finished,
    /// A Lua frame was pushed; the interpreter must run it.
    NeedInterpreter,
}

impl VM<'_> {
    /// `VM::beginRelayCall`: stage the relayed call on the stack and start it.
    pub(crate) fn begin_relay_call(
        &mut self,
        co: GcRef,
        relay: &CallFrame,
        callee: Value,
        args: &[Value],
    ) -> VmResult<bool> {
        let call_base = relay.relay_saved_top;
        self.ensure(co, call_base + 1 + args.len() + 16);
        self.set(co, call_base, callee);
        for (i, arg) in args.iter().enumerate() {
            self.set(co, call_base + 1 + i, *arg);
        }
        self.set_top(co, call_base + 1 + args.len());
        let mut r = relay.clone();
        r.closure = None;
        r.native = None;
        r.base = call_base;
        r.ret_base = call_base;
        r.num_wanted = -1;
        r.pc = 0;
        r.varargs.clear();
        r.last_hook_line = -1;
        r.is_pcall_boundary = false;
        r.is_relay_boundary = true;
        r.xpcall_handler = Value::Nil;
        self.co_mut(co).frames.push(r);
        self.prepare_or_invoke_call(co, call_base, args.len() as i32, call_base, -1, false)
    }

    /// `VM::collectRelayResults`: pop the relay frame and return its values.
    pub(crate) fn collect_relay_results(&mut self, co: GcRef) -> Vec<Value> {
        let base = self.frame(co).map_or(0, |f| f.base);
        let top = self.top(co);
        let count = top.saturating_sub(base);
        let rets = self.collect_values(co, base, count);
        if !self.co(co).frames.is_empty() {
            self.co_mut(co).frames.pop();
        }
        rets
    }

    /// `VM::runConcatRelay`: right-to-left concatenation with `__concat`.
    pub(crate) fn run_concat_relay(
        &mut self,
        co: GcRef,
        mut relay: CallFrame,
    ) -> VmResult<RelayOutcome> {
        loop {
            let idx = relay.relay_index;
            if idx <= relay.relay_first {
                self.ensure(co, relay.relay_dest + 1);
                self.set(co, relay.relay_dest, relay.relay_acc);
                let saved = relay.relay_saved_top;
                self.set_top(co, saved);
                return Ok(RelayOutcome::Finished);
            }
            let lhs = self.get(co, idx - 1);
            let acc = relay.relay_acc;
            let lhs_prim = matches!(lhs, Value::String(_) | Value::Number(_));
            let acc_prim = matches!(acc, Value::String(_) | Value::Number(_));
            if lhs_prim && acc_prim {
                let mut bytes: Vec<u8> = Vec::new();
                match lhs {
                    Value::String(s) => {
                        if let Some(b) = self.state.string_bytes(s) {
                            bytes.extend_from_slice(b);
                        }
                    }
                    Value::Number(n) => bytes.extend_from_slice(Self::format_number(n).as_bytes()),
                    _ => {}
                }
                match acc {
                    Value::String(s) => {
                        if let Some(b) = self.state.string_bytes(s) {
                            bytes.extend_from_slice(b);
                        }
                    }
                    Value::Number(n) => bytes.extend_from_slice(Self::format_number(n).as_bytes()),
                    _ => {}
                }
                let s = self.state.intern_string(&bytes);
                relay.relay_acc = Value::String(s);
                relay.relay_index = idx - 1;
                continue;
            }
            let mut mm = self
                .state
                .tm_concat
                .map(|tm| self.state.get_metamethod(lhs, tm))
                .unwrap_or(Value::Nil);
            if mm.is_nil() {
                mm = self
                    .state
                    .tm_concat
                    .map(|tm| self.state.get_metamethod(acc, tm))
                    .unwrap_or(Value::Nil);
            }
            if mm.is_nil() {
                return self.raise(
                    Some(co),
                    format!(
                        "attempt to concatenate {} with {}",
                        self.state.type_name(lhs),
                        self.state.type_name(acc)
                    ),
                    1,
                );
            }
            relay.relay_index = idx;
            if self.begin_relay_call(co, &relay, mm, &[lhs, acc])? {
                return Ok(RelayOutcome::NeedInterpreter);
            }
            let rets = self.collect_relay_results(co);
            relay.relay_acc = rets.first().copied().unwrap_or(Value::Nil);
            relay.relay_index = idx - 1;
        }
    }

    /// `VM::finishRelayCall`: complete the operation a relay frame was waiting
    /// on.
    pub(crate) fn finish_relay_call(
        &mut self,
        co: GcRef,
        relay: CallFrame,
        rets: Vec<Value>,
    ) -> VmResult<RelayOutcome> {
        let saved_top = relay.relay_saved_top;
        match relay.relay_kind {
            RelayKind::StoreValue => {
                let v = rets.first().copied().unwrap_or(Value::Nil);
                self.ensure(co, relay.relay_dest + 1);
                self.set(co, relay.relay_dest, v);
                self.set_top(co, saved_top);
                Ok(RelayOutcome::Finished)
            }
            RelayKind::StoreBool | RelayKind::StoreBoolInvert | RelayKind::StoreBoolNotLess => {
                let truthy = rets.first().is_some_and(|v| v.truthy());
                let result = if relay.relay_kind == RelayKind::StoreBool {
                    truthy
                } else {
                    !truthy
                };
                self.ensure(co, relay.relay_dest + 1);
                self.set(co, relay.relay_dest, Value::Boolean(result));
                self.set_top(co, saved_top);
                Ok(RelayOutcome::Finished)
            }
            RelayKind::StoreNone | RelayKind::HookDone => {
                self.set_top(co, saved_top);
                Ok(RelayOutcome::Finished)
            }
            RelayKind::Concat => {
                let mut relay = relay;
                relay.relay_acc = rets.first().copied().unwrap_or(Value::Nil);
                if relay.relay_index > 0 {
                    relay.relay_index -= 1;
                }
                self.run_concat_relay(co, relay)
            }
            RelayKind::IterResolve => {
                self.ensure(co, relay.relay_dest + 4);
                self.set(
                    co,
                    relay.relay_dest,
                    rets.first().copied().unwrap_or(Value::Nil),
                );
                self.set(
                    co,
                    relay.relay_dest + 1,
                    rets.get(1).copied().unwrap_or(Value::Nil),
                );
                self.set(
                    co,
                    relay.relay_dest + 2,
                    rets.get(2).copied().unwrap_or(Value::Nil),
                );
                self.set_top(co, saved_top);
                let ctrl_abs = relay.relay_dest;
                let n_vars = relay.relay_last as i32;
                let call_slot = ctrl_abs + 3;
                self.ensure(co, call_slot + n_vars as usize + 8);
                let g = self.get(co, ctrl_abs);
                let s = self.get(co, ctrl_abs + 1);
                let c = self.get(co, ctrl_abs + 2);
                self.set(co, call_slot, g);
                self.set(co, call_slot + 1, s);
                self.set(co, call_slot + 2, c);
                if self.prepare_or_invoke_call(co, call_slot, 2, call_slot, n_vars, false)? {
                    Ok(RelayOutcome::NeedInterpreter)
                } else {
                    Ok(RelayOutcome::Finished)
                }
            }
            RelayKind::None => {
                self.set_top(co, saved_top);
                Ok(RelayOutcome::Finished)
            }
        }
    }

    /// `VM::launchRelayValue`: run a relayed call to completion and read its
    /// destination register.
    pub(crate) fn launch_relay_value(
        &mut self,
        co: GcRef,
        relay: &CallFrame,
        callee: Value,
        args: &[Value],
    ) -> VmResult<Value> {
        let frame_count_before = self.frame_depth(co);
        if self.begin_relay_call(co, relay, callee, args)? {
            self.run_interpreter_loop(co, frame_count_before)?;
        } else {
            let rets = self.collect_relay_results(co);
            if self.finish_relay_call(co, relay.clone(), rets)? == RelayOutcome::NeedInterpreter {
                self.run_interpreter_loop(co, frame_count_before)?;
            }
        }
        if matches!(relay.relay_kind, RelayKind::StoreNone | RelayKind::HookDone) {
            return Ok(Value::Nil);
        }
        self.ensure(co, relay.relay_dest + 1);
        Ok(self.get(co, relay.relay_dest))
    }

    /// `VM::getTableRelay`.
    pub(crate) fn get_table_relay(
        &mut self,
        co: GcRef,
        obj: Value,
        key: Value,
        dest_abs: usize,
        saved_top: usize,
    ) -> VmResult<Value> {
        let mut cur = obj;
        for _ in 0..MAX_META_CHAIN {
            if let Value::Table(t) = cur {
                let v = self.state.table_get(t, key);
                if !v.is_nil() {
                    return Ok(v);
                }
                let Some(mt) = self.state.table(t).and_then(|t| t.metatable) else {
                    return Ok(Value::Nil);
                };
                let idx_mm = self
                    .state
                    .tm_index
                    .map(|tm| self.state.table_get(mt, Value::String(tm)))
                    .unwrap_or(Value::Nil);
                if idx_mm.is_nil() {
                    return Ok(Value::Nil);
                }
                if idx_mm.is_callable() {
                    let mut relay = CallFrame::default();
                    relay.relay_kind = RelayKind::StoreValue;
                    relay.relay_dest = dest_abs;
                    relay.relay_saved_top = saved_top;
                    return self.launch_relay_value(co, &relay, idx_mm, &[cur, key]);
                }
                if idx_mm.is_tab() {
                    cur = idx_mm;
                    continue;
                }
                let mut relay = CallFrame::default();
                relay.relay_kind = RelayKind::StoreValue;
                relay.relay_dest = dest_abs;
                relay.relay_saved_top = saved_top;
                return self.launch_relay_value(co, &relay, idx_mm, &[cur, key]);
            }

            if let Value::Vector(vec) = cur {
                if let Some(prop) = self.string_value(key) {
                    if let Some(v) = vector_property(vec, &prop) {
                        return Ok(v);
                    }
                }
            }

            let idx_mm = self
                .state
                .tm_index
                .map(|tm| self.state.get_metamethod(cur, tm))
                .unwrap_or(Value::Nil);
            if !idx_mm.is_nil() {
                if idx_mm.is_tab() {
                    cur = idx_mm;
                    continue;
                }
                let mut relay = CallFrame::default();
                relay.relay_kind = RelayKind::StoreValue;
                relay.relay_dest = dest_abs;
                relay.relay_saved_top = saved_top;
                return self.launch_relay_value(co, &relay, idx_mm, &[cur, key]);
            }

            let key_text = self.value_to_string_lossy(co, key)?;
            return self.raise(
                Some(co),
                format!(
                    "attempt to index {} with '{}'",
                    self.state.type_name(cur),
                    key_text
                ),
                1,
            );
        }
        self.raise(Some(co), "'__index' chain too long; possible loop", 1)
    }

    /// `VM::setTableRelay`.
    pub(crate) fn set_table_relay(
        &mut self,
        co: GcRef,
        obj: Value,
        key: Value,
        val: Value,
        saved_top: usize,
    ) -> VmResult<()> {
        let mut cur = obj;
        for _ in 0..MAX_META_CHAIN {
            if let Value::Table(t) = cur {
                if key.is_nil() {
                    return self.raise(Some(co), "table index is nil", 1);
                }
                if let Value::Number(n) = key {
                    if n.is_nan() {
                        return self.raise(Some(co), "table index is NaN", 1);
                    }
                }
                let existing = self.state.table_get(t, key);
                if !existing.is_nil() {
                    let (frozen, readonly) = self
                        .state
                        .table(t)
                        .map_or((false, false), |t| (t.frozen, t.readonly));
                    if frozen || readonly {
                        return self.raise(Some(co), "attempt to modify a readonly table", 1);
                    }
                    self.state.table_set(t, key, val);
                    self.state.write_barrier_val(t, key);
                    self.state.write_barrier_val(t, val);
                    return Ok(());
                }
                if let Some(mt) = self.state.table(t).and_then(|t| t.metatable) {
                    let new_idx = self
                        .state
                        .tm_new_index
                        .map(|tm| self.state.table_get(mt, Value::String(tm)))
                        .unwrap_or(Value::Nil);
                    if !new_idx.is_nil() {
                        if new_idx.is_tab() {
                            cur = new_idx;
                            continue;
                        }
                        let mut relay = CallFrame::default();
                        relay.relay_kind = RelayKind::StoreNone;
                        relay.relay_saved_top = saved_top;
                        self.launch_relay_value(co, &relay, new_idx, &[cur, key, val])?;
                        return Ok(());
                    }
                }
                let (frozen, readonly) = self
                    .state
                    .table(t)
                    .map_or((false, false), |t| (t.frozen, t.readonly));
                if frozen || readonly {
                    return self.raise(Some(co), "attempt to modify a readonly table", 1);
                }
                self.state.table_set(t, key, val);
                self.state.write_barrier_val(t, key);
                self.state.write_barrier_val(t, val);
                return Ok(());
            }

            let new_idx = self
                .state
                .tm_new_index
                .map(|tm| self.state.get_metamethod(cur, tm))
                .unwrap_or(Value::Nil);
            if !new_idx.is_nil() {
                if new_idx.is_tab() {
                    cur = new_idx;
                    continue;
                }
                let mut relay = CallFrame::default();
                relay.relay_kind = RelayKind::StoreNone;
                relay.relay_saved_top = saved_top;
                self.launch_relay_value(co, &relay, new_idx, &[cur, key, val])?;
                return Ok(());
            }

            let key_text = self.value_to_string_lossy(co, key)?;
            return self.raise(
                Some(co),
                format!(
                    "attempt to index {} with '{}'",
                    self.state.type_name(cur),
                    key_text
                ),
                1,
            );
        }
        self.raise(Some(co), "'__newindex' chain too long; possible loop", 1)
    }

    /// `VM::getLengthRelay`.
    pub(crate) fn get_length_relay(
        &mut self,
        co: GcRef,
        obj: Value,
        dest_abs: usize,
        saved_top: usize,
    ) -> VmResult<Value> {
        match obj {
            Value::String(s) => {
                return Ok(Value::Number(
                    self.state.string_bytes(s).map_or(0, |b| b.len()) as f64,
                ))
            }
            Value::Buffer(b) => {
                return Ok(Value::Number(
                    self.state.buffer(b).map_or(0, |b| b.bytes.len()) as f64,
                ))
            }
            _ => {}
        }
        let len_mm = self
            .state
            .tm_len
            .map(|tm| self.state.get_metamethod(obj, tm))
            .unwrap_or(Value::Nil);
        if !len_mm.is_nil() {
            let mut relay = CallFrame::default();
            relay.relay_kind = RelayKind::StoreValue;
            relay.relay_dest = dest_abs;
            relay.relay_saved_top = saved_top;
            return self.launch_relay_value(co, &relay, len_mm, &[obj]);
        }
        if let Value::Table(t) = obj {
            return Ok(Value::Number(
                self.state.table(t).map_or(0, |t| t.length()) as f64
            ));
        }
        self.raise(
            Some(co),
            format!(
                "attempt to get length of a {} value",
                self.state.type_name(obj)
            ),
            1,
        )
    }

    /// `VM::concatRangeRelay`.
    pub(crate) fn concat_range_relay(
        &mut self,
        co: GcRef,
        first_abs: usize,
        last_abs: usize,
        dest_abs: usize,
        saved_top: usize,
    ) -> VmResult<Value> {
        if first_abs > last_abs {
            let empty = self.state.intern_str("");
            return Ok(Value::String(empty));
        }
        let all_primitive = (first_abs..=last_abs)
            .all(|i| matches!(self.get(co, i), Value::String(_) | Value::Number(_)));
        if all_primitive {
            let mut combined: Vec<u8> = Vec::new();
            for i in first_abs..=last_abs {
                match self.get(co, i) {
                    Value::String(s) => {
                        if let Some(b) = self.state.string_bytes(s) {
                            combined.extend_from_slice(b);
                        }
                    }
                    Value::Number(n) => {
                        combined.extend_from_slice(Self::format_number(n).as_bytes())
                    }
                    _ => {}
                }
            }
            let s = self.state.intern_string(&combined);
            return Ok(Value::String(s));
        }

        let mut relay = CallFrame::default();
        relay.relay_kind = RelayKind::Concat;
        relay.relay_dest = dest_abs;
        relay.relay_saved_top = saved_top;
        relay.relay_first = first_abs;
        relay.relay_last = last_abs;
        relay.relay_index = last_abs;
        relay.relay_acc = self.get(co, last_abs);
        let frame_count_before = self.frame_depth(co);
        if self.run_concat_relay(co, relay)? == RelayOutcome::NeedInterpreter {
            self.run_interpreter_loop(co, frame_count_before)?;
        }
        self.ensure(co, dest_abs + 1);
        Ok(self.get(co, dest_abs))
    }

    /// `VM::equalValuesRelay`.
    pub(crate) fn equal_values_relay(
        &mut self,
        co: GcRef,
        a: Value,
        b: Value,
        dest_abs: usize,
        saved_top: usize,
        invert: bool,
    ) -> VmResult<bool> {
        let mut fast = false;
        if a.val_type() != b.val_type() {
            fast = false;
        } else if a.raw_equal(b) {
            fast = true;
        } else if a.is_tab() || a.is_udata() {
            let mm1 = self
                .state
                .tm_eq
                .map(|tm| self.state.get_metamethod(a, tm))
                .unwrap_or(Value::Nil);
            let mm2 = self
                .state
                .tm_eq
                .map(|tm| self.state.get_metamethod(b, tm))
                .unwrap_or(Value::Nil);
            let mm = if !mm1.is_nil() { mm1 } else { mm2 };
            if !mm.is_nil() {
                let mut relay = CallFrame::default();
                relay.relay_kind = if invert {
                    RelayKind::StoreBoolInvert
                } else {
                    RelayKind::StoreBool
                };
                relay.relay_dest = dest_abs;
                relay.relay_saved_top = saved_top;
                return Ok(self.launch_relay_value(co, &relay, mm, &[a, b])?.truthy());
            }
        }
        Ok(if invert { !fast } else { fast })
    }

    /// `VM::lessThanRelay`.
    pub(crate) fn less_than_relay(
        &mut self,
        co: GcRef,
        a: Value,
        b: Value,
        dest_abs: usize,
        saved_top: usize,
    ) -> VmResult<bool> {
        match (a, b) {
            (Value::Number(x), Value::Number(y)) => return Ok(x < y),
            (Value::String(x), Value::String(y)) => {
                let xb = self.state.string_bytes(x).unwrap_or(&[]).to_vec();
                let yb = self.state.string_bytes(y).unwrap_or(&[]).to_vec();
                return Ok(xb < yb);
            }
            _ => {}
        }
        let mut mm = self
            .state
            .tm_lt
            .map(|tm| self.state.get_metamethod(a, tm))
            .unwrap_or(Value::Nil);
        if mm.is_nil() {
            mm = self
                .state
                .tm_lt
                .map(|tm| self.state.get_metamethod(b, tm))
                .unwrap_or(Value::Nil);
        }
        if !mm.is_nil() {
            let mut relay = CallFrame::default();
            relay.relay_kind = RelayKind::StoreBool;
            relay.relay_dest = dest_abs;
            relay.relay_saved_top = saved_top;
            return Ok(self.launch_relay_value(co, &relay, mm, &[a, b])?.truthy());
        }
        self.raise(
            Some(co),
            format!(
                "attempt to compare {} < {}",
                self.state.type_name(a),
                self.state.type_name(b)
            ),
            1,
        )
    }

    /// `VM::lessEqualRelay`.
    pub(crate) fn less_equal_relay(
        &mut self,
        co: GcRef,
        a: Value,
        b: Value,
        dest_abs: usize,
        saved_top: usize,
    ) -> VmResult<bool> {
        match (a, b) {
            (Value::Number(x), Value::Number(y)) => return Ok(x <= y),
            (Value::String(x), Value::String(y)) => {
                let xb = self.state.string_bytes(x).unwrap_or(&[]).to_vec();
                let yb = self.state.string_bytes(y).unwrap_or(&[]).to_vec();
                return Ok(xb <= yb);
            }
            _ => {}
        }
        let mut mm = self
            .state
            .tm_le
            .map(|tm| self.state.get_metamethod(a, tm))
            .unwrap_or(Value::Nil);
        if mm.is_nil() {
            mm = self
                .state
                .tm_le
                .map(|tm| self.state.get_metamethod(b, tm))
                .unwrap_or(Value::Nil);
        }
        if !mm.is_nil() {
            let mut relay = CallFrame::default();
            relay.relay_kind = RelayKind::StoreBool;
            relay.relay_dest = dest_abs;
            relay.relay_saved_top = saved_top;
            return Ok(self.launch_relay_value(co, &relay, mm, &[a, b])?.truthy());
        }
        let mut lt_mm = self
            .state
            .tm_lt
            .map(|tm| self.state.get_metamethod(b, tm))
            .unwrap_or(Value::Nil);
        if lt_mm.is_nil() {
            lt_mm = self
                .state
                .tm_lt
                .map(|tm| self.state.get_metamethod(a, tm))
                .unwrap_or(Value::Nil);
        }
        if !lt_mm.is_nil() {
            let mut relay = CallFrame::default();
            relay.relay_kind = RelayKind::StoreBoolNotLess;
            relay.relay_dest = dest_abs;
            relay.relay_saved_top = saved_top;
            return Ok(self
                .launch_relay_value(co, &relay, lt_mm, &[b, a])?
                .truthy());
        }
        self.raise(
            Some(co),
            format!(
                "attempt to compare {} <= {}",
                self.state.type_name(a),
                self.state.type_name(b)
            ),
            1,
        )
    }

    /// `VM::evalArithRelay`.
    pub(crate) fn eval_arith_relay(
        &mut self,
        co: GcRef,
        op: clvm_core::Op,
        lhs: Value,
        rhs: Value,
        dest_abs: usize,
        saved_top: usize,
    ) -> VmResult<Value> {
        if lhs.is_vec() || rhs.is_vec() {
            if let Some(v) = Self::vector_arith_relay(op, lhs, rhs) {
                return Ok(v);
            }
        }
        if let (Some(a), Some(b)) = (self.try_coerce_number(lhs), self.try_coerce_number(rhs)) {
            match op {
                clvm_core::Op::Add => return Ok(Value::Number(a + b)),
                clvm_core::Op::Sub => return Ok(Value::Number(a - b)),
                clvm_core::Op::Mul => return Ok(Value::Number(a * b)),
                clvm_core::Op::Div => return Ok(Value::Number(a / b)),
                clvm_core::Op::IDiv => return Ok(Value::Number(floor_div(a, b))),
                clvm_core::Op::Mod => return Ok(Value::Number(luau_mod(a, b))),
                clvm_core::Op::Pow => return Ok(Value::Number(a.powf(b))),
                _ => {}
            }
        }
        let (tm_name, op_desc) = self.arith_metamethod(op);
        if let Some(tm) = tm_name {
            let mut mm = self.state.get_metamethod(lhs, tm);
            if mm.is_nil() {
                mm = self.state.get_metamethod(rhs, tm);
            }
            if !mm.is_nil() {
                let mut relay = CallFrame::default();
                relay.relay_kind = RelayKind::StoreValue;
                relay.relay_dest = dest_abs;
                relay.relay_saved_top = saved_top;
                return self.launch_relay_value(co, &relay, mm, &[lhs, rhs]);
            }
        }
        self.raise(
            Some(co),
            format!(
                "attempt to perform arithmetic ({}) on {} and {}",
                op_desc,
                self.state.type_name(lhs),
                self.state.type_name(rhs)
            ),
            1,
        )
    }

    fn vector_arith_relay(op: clvm_core::Op, lhs: Value, rhs: Value) -> Option<Value> {
        // Same table as the plain path; kept separate to mirror the C++ pair.
        match (lhs, rhs) {
            (Value::Vector(a), Value::Vector(b)) => match op {
                clvm_core::Op::Add => Some(Value::Vector(clvm_core::Vec3::new(
                    a.x + b.x,
                    a.y + b.y,
                    a.z + b.z,
                ))),
                clvm_core::Op::Sub => Some(Value::Vector(clvm_core::Vec3::new(
                    a.x - b.x,
                    a.y - b.y,
                    a.z - b.z,
                ))),
                clvm_core::Op::Mul => Some(Value::Vector(clvm_core::Vec3::new(
                    a.x * b.x,
                    a.y * b.y,
                    a.z * b.z,
                ))),
                clvm_core::Op::Div => Some(Value::Vector(clvm_core::Vec3::new(
                    a.x / b.x,
                    a.y / b.y,
                    a.z / b.z,
                ))),
                clvm_core::Op::IDiv => Some(Value::Vector(clvm_core::Vec3::new(
                    (a.x / b.x).floor(),
                    (a.y / b.y).floor(),
                    (a.z / b.z).floor(),
                ))),
                _ => None,
            },
            (Value::Vector(a), Value::Number(n)) => {
                let s = n as f32;
                match op {
                    clvm_core::Op::Mul => Some(Value::Vector(clvm_core::Vec3::new(
                        a.x * s,
                        a.y * s,
                        a.z * s,
                    ))),
                    clvm_core::Op::Div => Some(Value::Vector(clvm_core::Vec3::new(
                        a.x / s,
                        a.y / s,
                        a.z / s,
                    ))),
                    clvm_core::Op::IDiv => Some(Value::Vector(clvm_core::Vec3::new(
                        (a.x / s).floor(),
                        (a.y / s).floor(),
                        (a.z / s).floor(),
                    ))),
                    _ => None,
                }
            }
            (Value::Number(n), Value::Vector(b)) => {
                let s = n as f32;
                match op {
                    clvm_core::Op::Mul => Some(Value::Vector(clvm_core::Vec3::new(
                        s * b.x,
                        s * b.y,
                        s * b.z,
                    ))),
                    clvm_core::Op::Div => Some(Value::Vector(clvm_core::Vec3::new(
                        s / b.x,
                        s / b.y,
                        s / b.z,
                    ))),
                    clvm_core::Op::IDiv => Some(Value::Vector(clvm_core::Vec3::new(
                        (s / b.x).floor(),
                        (s / b.y).floor(),
                        (s / b.z).floor(),
                    ))),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    /// `VM::evalUnaryMinusRelay`.
    pub(crate) fn eval_unary_minus_relay(
        &mut self,
        co: GcRef,
        v: Value,
        dest_abs: usize,
        saved_top: usize,
    ) -> VmResult<Value> {
        if let Some(n) = self.try_coerce_number(v) {
            return Ok(Value::Number(-n));
        }
        if let Value::Vector(vec) = v {
            return Ok(Value::Vector(clvm_core::Vec3::new(-vec.x, -vec.y, -vec.z)));
        }
        let mm = self
            .state
            .tm_unm
            .map(|tm| self.state.get_metamethod(v, tm))
            .unwrap_or(Value::Nil);
        if !mm.is_nil() {
            let mut relay = CallFrame::default();
            relay.relay_kind = RelayKind::StoreValue;
            relay.relay_dest = dest_abs;
            relay.relay_saved_top = saved_top;
            return self.launch_relay_value(co, &relay, mm, &[v, v]);
        }
        self.raise(
            Some(co),
            format!(
                "attempt to perform arithmetic (unm) on {}",
                self.state.type_name(v)
            ),
            1,
        )
    }

    /// `VM::resolveIterRelay`.
    pub(crate) fn resolve_iter_relay(
        &mut self,
        co: GcRef,
        iter_mm: Value,
        gen: Value,
        ctrl_abs: usize,
        n_vars: i32,
        saved_top: usize,
    ) -> VmResult<Value> {
        let mut relay = CallFrame::default();
        relay.relay_kind = RelayKind::IterResolve;
        relay.relay_dest = ctrl_abs;
        relay.relay_last = n_vars as usize;
        relay.relay_saved_top = saved_top;
        self.launch_relay_value(co, &relay, iter_mm, &[gen])?;
        self.ensure(co, ctrl_abs + 4);
        Ok(self.get(co, ctrl_abs))
    }
}
