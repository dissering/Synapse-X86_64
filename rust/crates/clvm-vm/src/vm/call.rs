//! Call preparation and frame return, mirroring `VM::prepareOrInvokeCall` and
//! `VM::finishFrameReturn`.

use clvm_core::{CallFrame, GcRef, NativeFunc, RelayKind, Value};

use crate::vm::{VmResult, MAX_CALL_FRAMES, MAX_META_CHAIN, VM};

impl VM<'_> {
    /// Fetch a native's callable implementation without holding a heap borrow.
    pub(crate) fn native_func(&self, nat: GcRef) -> Option<NativeFunc> {
        self.state.native(nat).map(|n| n.func.clone())
    }

    /// Prepare a call at `callee_abs`: push a Lua frame or run a native.
    ///
    /// Returns true when a frame was pushed (or a Lua frame reused) so the
    /// interpreter loop must continue; false when the native already completed.
    pub(crate) fn prepare_or_invoke_call(
        &mut self,
        co: GcRef,
        callee_abs: usize,
        mut nargs: i32,
        ret_base_abs: usize,
        num_wanted: i32,
        is_tail_call: bool,
    ) -> VmResult<bool> {
        if self.frame_depth(co) >= MAX_CALL_FRAMES {
            return self.raise(Some(co), "stack overflow", 1);
        }

        // Resolve hookTarget / __call chain.
        for _ in 0..MAX_META_CHAIN {
            let callee = self.get(co, callee_abs);
            match callee {
                Value::Closure(r) => {
                    if let Some(target) = self.state.closure(r).map(|c| c.hook_target) {
                        if !target.is_nil() {
                            self.set(co, callee_abs, target);
                            continue;
                        }
                    }
                }
                Value::Native(r) => {
                    if let Some(target) = self.state.native(r).map(|n| n.hook_target) {
                        if !target.is_nil() {
                            self.set(co, callee_abs, target);
                            continue;
                        }
                    }
                }
                _ => {}
            }
            if callee.is_fun() || callee.is_nat() {
                break;
            }
            let call_mm = self
                .state
                .tm_call
                .map(|tm| self.state.get_metamethod(callee, tm))
                .unwrap_or(Value::Nil);
            if call_mm.is_nil() {
                let mut message =
                    format!("attempt to call a {} value", self.state.type_name(callee));
                if callee.is_tab() {
                    if let Value::Table(t) = callee {
                        let mut keys = String::new();
                        let mut kcount = 0;
                        if let Some(tab) = self.state.table(t) {
                            for e in &tab.entries {
                                if !e.alive || e.val.is_nil() {
                                    continue;
                                }
                                if let Value::String(k) = e.key {
                                    if let Some(bytes) = self.state.string_bytes(k) {
                                        if kcount > 0 {
                                            keys.push(',');
                                        }
                                        let text = String::from_utf8_lossy(bytes);
                                        keys.push_str(&text.chars().take(24).collect::<String>());
                                        kcount += 1;
                                        if kcount >= 6 {
                                            break;
                                        }
                                    }
                                }
                            }
                        }
                        if !keys.is_empty() {
                            message.push_str(&format!(" (table keys: {})", keys));
                        }
                    }
                }
                return self.raise(Some(co), message, 1);
            }
            // Shift arguments right by one to insert `callee` as `self`.
            self.ensure(co, callee_abs + nargs as usize + 4);
            let mut i = nargs;
            while i >= 1 {
                let v = self.get(co, callee_abs + i as usize);
                self.set(co, callee_abs + 1 + i as usize, v);
                i -= 1;
            }
            self.set(co, callee_abs + 1, callee);
            self.set(co, callee_abs, call_mm);
            nargs += 1;
        }

        let callee = self.get(co, callee_abs);
        if !callee.is_nat() && !callee.is_fun() {
            return self.raise(Some(co), "'__call' chain too long; possible loop", 1);
        }

        if let Value::Native(nat) = callee {
            let mut nat_frame = CallFrame::default();
            nat_frame.native = Some(nat);
            nat_frame.base = callee_abs + 1;
            nat_frame.func_idx = callee_abs;
            nat_frame.ret_base = ret_base_abs;
            nat_frame.num_wanted = num_wanted;

            let mut popped_tail_caller = false;
            if is_tail_call
                && !self.co(co).frames.is_empty()
                && !self.frame(co).is_some_and(|f| f.is_pcall_boundary)
            {
                let tail_caller = self.co_mut(co).frames.pop().expect("non-empty");
                self.state.close_upvals(co, tail_caller.base);
                nat_frame.ret_base = tail_caller.ret_base;
                nat_frame.num_wanted = tail_caller.num_wanted;
                popped_tail_caller = true;
            }

            self.co_mut(co).frames.push(nat_frame);
            let nat_ret_base = self
                .co(co)
                .frames
                .last()
                .map_or(ret_base_abs, |f| f.ret_base);
            let nat_wanted = self
                .co(co)
                .frames
                .last()
                .map_or(num_wanted, |f| f.num_wanted);
            self.ensure(co, callee_abs + nargs as usize + 32);
            self.set_top(co, callee_abs + 1 + nargs as usize);

            let func = self.native_func(nat).expect("native handle resolves");
            let result = match func {
                NativeFunc::Plain(f) => f(self.state, co, nargs, callee_abs + 1),
                NativeFunc::Dynamic(rc) => rc(self.state, co, nargs, callee_abs + 1),
            };

            let nret = result?;
            // A sandbox memory failure inside the native is raised here, with
            // the native frame still on the stack, exactly like the C++ throw.
            if let Some(sig) = self.state.take_pending_error() {
                return Err(clvm_core::VmSignal::Error(sig));
            }
            self.co_mut(co).frames.pop();
            let actual_ret = nret.max(0) as usize;
            let top = self.top(co);
            let res_start = top.saturating_sub(actual_ret);
            let mut rets: Vec<Value> = Vec::with_capacity(actual_ret);
            for i in 0..actual_ret {
                rets.push(if res_start + i < top {
                    self.get(co, res_start + i)
                } else {
                    Value::Nil
                });
            }

            let dst = nat_ret_base;
            if nat_wanted < 0 {
                self.ensure(co, dst + actual_ret + 4);
                for (i, v) in rets.iter().enumerate() {
                    self.set(co, dst + i, *v);
                }
                self.set_top(co, dst + actual_ret);
            } else {
                let wanted = nat_wanted as usize;
                self.ensure(co, dst + wanted + 4);
                for i in 0..wanted {
                    self.set(co, dst + i, rets.get(i).copied().unwrap_or(Value::Nil));
                }
                self.set_top(co, dst + wanted);
                if let Some(min_top) = self.caller_min_top(co) {
                    if self.top(co) < min_top {
                        self.set_top(co, min_top);
                    }
                }
            }
            return Ok(popped_tail_caller);
        }

        let cl = match callee {
            Value::Closure(r) => r,
            _ => return self.raise(Some(co), "'__call' chain too long; possible loop", 1),
        };
        let Some(proto_ref) = self.state.closure(cl).and_then(|c| c.proto) else {
            return self.raise(Some(co), "attempt to call a function with no prototype", 1);
        };
        let (nparams, is_vararg, max_stack) = self
            .state
            .proto(proto_ref)
            .map(|p| (p.num_params, p.is_vararg, p.max_stack_size))
            .unwrap_or((0, false, 2));

        if is_tail_call
            && !self.co(co).frames.is_empty()
            && self.frame(co).is_some_and(|f| f.closure.is_some())
            && !self.frame(co).is_some_and(|f| f.is_pcall_boundary)
        {
            // Reuse the current frame in place for an O(1) tail call.
            let (cur_base, cur_func_idx) = {
                let f = self.frame(co).expect("non-empty");
                (f.base, f.func_idx)
            };
            self.state.close_upvals(co, cur_base);

            let mut extra_varargs: Vec<Value> = Vec::new();
            if is_vararg && nargs > nparams {
                for i in nparams..nargs {
                    extra_varargs.push(self.get(co, callee_abs + 1 + i as usize));
                }
            }

            let dst_base = cur_base;
            self.ensure(co, dst_base + max_stack.max(0) as usize + 16);
            self.set(co, cur_func_idx, callee);

            let copy_params = nargs.min(nparams);
            for i in 0..copy_params {
                let v = self.get(co, callee_abs + 1 + i as usize);
                self.set(co, dst_base + i as usize, v);
            }
            for i in copy_params..max_stack {
                self.set(co, dst_base + i as usize, Value::Nil);
            }

            {
                let f = self.frame_mut(co).expect("non-empty");
                f.closure = Some(cl);
                f.native = None;
                f.pc = 0;
                f.varargs = extra_varargs;
            }
            self.set_top(co, dst_base + max_stack.max(0) as usize);
            return Ok(true);
        }

        // Normal Lua call: push a frame.
        let mut frame = CallFrame::default();
        frame.closure = Some(cl);
        frame.func_idx = callee_abs;
        frame.base = callee_abs + 1;
        frame.ret_base = ret_base_abs;
        frame.num_wanted = num_wanted;
        frame.pc = 0;

        if is_vararg && nargs > nparams {
            for i in nparams..nargs {
                let v = self.get(co, frame.base + i as usize);
                frame.varargs.push(v);
            }
        }

        self.ensure(co, frame.base + max_stack.max(0) as usize + 16);
        for i in nargs..max_stack {
            self.set(co, frame.base + i as usize, Value::Nil);
        }
        let top = frame.base + max_stack.max(0) as usize;
        self.set_top(co, top);
        self.co_mut(co).frames.push(frame);
        Ok(true)
    }

    /// Pop a finished Lua frame and copy its results into the caller.
    pub(crate) fn finish_frame_return(&mut self, co: GcRef, ret_src_abs: usize, ret_count: usize) {
        let finished = self.co_mut(co).frames.pop().expect("a frame is running");
        self.state.close_upvals(co, finished.base);

        // Copy first: the source range may overlap the destination.
        let rets = self.collect_values(co, ret_src_abs, ret_count);

        let dst = finished.ret_base;
        if finished.num_wanted < 0 {
            self.ensure(co, dst + ret_count + 8);
            for (i, v) in rets.iter().enumerate() {
                self.set(co, dst + i, *v);
            }
            self.set_top(co, dst + ret_count);
        } else {
            let wanted = finished.num_wanted as usize;
            self.ensure(co, dst + wanted + 8);
            for i in 0..wanted {
                self.set(co, dst + i, rets.get(i).copied().unwrap_or(Value::Nil));
            }
            self.set_top(co, dst + wanted);
            if let Some(min_top) = self.caller_min_top(co) {
                if self.top(co) < min_top {
                    self.set_top(co, min_top);
                }
            }
        }
    }

    /// Handle a runtime error caught inside the interpreter loop.
    ///
    /// Returns Ok(()) when a pcall or hook boundary absorbed it; Err when it
    /// must keep propagating.
    pub(crate) fn handle_loop_error(
        &mut self,
        co: GcRef,
        stop_depth: usize,
        err: clvm_core::RuntimeErrorSignal,
    ) -> VmResult<()> {
        let mut caught_by_pcall = false;
        let mut caught_by_hook = false;
        let mut idx = self.frame_depth(co);
        while idx > stop_depth {
            let (is_hook, is_pcall, saved_top, handler) = {
                let f = &self.co(co).frames[idx - 1];
                (
                    f.is_relay_boundary && f.relay_kind == RelayKind::HookDone,
                    f.is_pcall_boundary,
                    f.relay_saved_top,
                    f.xpcall_handler,
                )
            };
            if is_hook {
                while self.frame_depth(co) >= idx {
                    let base = self.co(co).frames.last().map_or(0, |f| f.base);
                    self.state.close_upvals(co, base);
                    self.co_mut(co).frames.pop();
                }
                self.set_top(co, saved_top);
                caught_by_hook = true;
                break;
            }
            if is_pcall {
                let mut err_val = if err.err_val.is_nil() {
                    Value::String(self.state.intern_str(&err.message))
                } else {
                    err.err_val
                };
                if !handler.is_nil() {
                    let back_base = self.co(co).frames.last().map_or(0, |f| f.base);
                    let new_top = self.top(co).max(back_base + 16);
                    self.set_top(co, new_top);
                    match self.call_value(Some(co), handler, &[err_val], 1) {
                        Ok(hres) => err_val = hres.first().copied().unwrap_or(Value::Nil),
                        Err(clvm_core::VmSignal::Yield(y)) => {
                            return Err(clvm_core::VmSignal::Yield(y))
                        }
                        Err(clvm_core::VmSignal::Error(_)) => {
                            err_val =
                                Value::String(self.state.intern_str("error in error handling"));
                        }
                    }
                }
                while self.frame_depth(co) > idx {
                    let base = self.co(co).frames.last().map_or(0, |f| f.base);
                    self.state.close_upvals(co, base);
                    self.co_mut(co).frames.pop();
                }
                let pcall_frame = self.co_mut(co).frames.pop().expect("boundary frame");
                self.state.close_upvals(co, pcall_frame.base);
                let rets = [Value::Boolean(false), err_val];
                let dst = pcall_frame.ret_base;
                if pcall_frame.num_wanted < 0 {
                    self.ensure(co, dst + rets.len() + 8);
                    self.write_values(co, dst, &rets);
                    self.set_top(co, dst + rets.len());
                } else {
                    let wanted = pcall_frame.num_wanted as usize;
                    self.ensure(co, dst + wanted + 8);
                    for i in 0..wanted {
                        self.set(co, dst + i, rets.get(i).copied().unwrap_or(Value::Nil));
                    }
                    self.set_top(co, dst + wanted);
                    if let Some(min_top) = self.caller_min_top(co) {
                        if self.top(co) < min_top {
                            self.set_top(co, min_top);
                        }
                    }
                }
                caught_by_pcall = true;
                break;
            }
            idx -= 1;
        }
        if !caught_by_pcall && !caught_by_hook {
            return Err(clvm_core::VmSignal::Error(err));
        }
        Ok(())
    }
}
