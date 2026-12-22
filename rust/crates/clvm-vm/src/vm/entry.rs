//! Public execution entry points and the coroutine engine, mirroring the
//! second half of `vm.cpp`.

use clvm_core::{CallResult, CoStatus, GcRef, RuntimeYieldSignal, Value, VmSignal};

use crate::vm::{VmResult, VM};

impl VM<'_> {
    /// Call any callable value synchronously, mirroring `VM::callValue`.
    pub fn call_value(
        &mut self,
        co: Option<GcRef>,
        callee: Value,
        args: &[Value],
        num_wanted: i32,
    ) -> VmResult<Vec<Value>> {
        let co = co.unwrap_or_else(|| self.state.current_thread());
        let saved_top = self.call_base_for_current_frame(co);
        let call_base = saved_top;
        self.ensure(co, call_base + args.len() + 16);
        self.set(co, call_base, callee);
        for (i, a) in args.iter().enumerate() {
            self.set(co, call_base + 1 + i, *a);
        }
        self.set_top(co, call_base + 1 + args.len());

        let stop_depth = self.frame_depth(co);
        if self.prepare_or_invoke_call(
            co,
            call_base,
            args.len() as i32,
            call_base,
            num_wanted,
            false,
        )? {
            self.run_interpreter_loop(co, stop_depth)?;
        }

        let mut res_count = self.top(co).saturating_sub(call_base);
        if num_wanted >= 0 {
            res_count = num_wanted as usize;
        }
        let results = self.collect_values(co, call_base, res_count);
        self.set_top(co, saved_top);
        Ok(results)
    }

    /// Protected call, mirroring `VM::protectedCall`.
    ///
    /// Runtime errors are captured in the returned [`CallResult`]; a yield
    /// propagates to the resumer.
    pub fn protected_call(
        &mut self,
        co: Option<GcRef>,
        callee: Value,
        args: &[Value],
        err_handler: Option<Value>,
    ) -> VmResult<CallResult> {
        let co = co.unwrap_or_else(|| self.state.current_thread());
        let mut out = CallResult::default();
        let saved_depth = self.frame_depth(co);
        let saved_top = self.call_base_for_current_frame(co);

        match self.call_value(Some(co), callee, args, -1) {
            Ok(values) => {
                out.values = values;
                out.ok = true;
            }
            Err(VmSignal::Yield(y)) => return Err(VmSignal::Yield(y)),
            Err(VmSignal::Error(err)) => {
                out.ok = false;
                out.error_value = err.err_val;
                out.error_message = err.message.clone();
                out.traceback = err.traceback.clone();

                if let Some(handler) = err_handler {
                    if !handler.is_nil() {
                        let back_base = self.frame(co).map_or(saved_top, |f| f.base + 16);
                        let new_top = self.top(co).max(back_base);
                        self.set_top(co, new_top);
                        match self.call_value(Some(co), handler, &[out.error_value], 1) {
                            Ok(hres) => {
                                out.error_value = hres.first().copied().unwrap_or(Value::Nil);
                                out.error_message = self
                                    .value_to_string_lossy(co, out.error_value)
                                    .unwrap_or_default();
                            }
                            Err(VmSignal::Yield(y)) => return Err(VmSignal::Yield(y)),
                            Err(VmSignal::Error(_)) => {
                                out.error_message = "error in error handling".into();
                                out.error_value =
                                    Value::String(self.state.intern_str("error in error handling"));
                            }
                        }
                    }
                }

                let unwind_base = if self.frame_depth(co) > saved_depth {
                    self.co(co).frames[saved_depth].base
                } else {
                    saved_top
                };
                self.state.close_upvals(co, unwind_base);
                while self.frame_depth(co) > saved_depth {
                    self.co_mut(co).frames.pop();
                }
                self.set_top(co, saved_top);
            }
        }
        Ok(out)
    }

    /// Execute a prototype as a top-level chunk, mirroring `VM::executeProto`.
    pub fn execute_proto(
        &mut self,
        co: Option<GcRef>,
        proto: GcRef,
        args: &[Value],
    ) -> VmResult<CallResult> {
        let co = co.unwrap_or_else(|| self.state.main_thread());
        let globals = self.state.globals();
        let cl = self.state.new_closure(Some(proto), Some(globals));
        self.state.push_temp_root(cl);
        let res = self.protected_call(Some(co), Value::Closure(cl), args, None);
        self.state.pop_temp_root(1);
        res
    }

    /// Yield the current coroutine, mirroring `VM::yieldCurrentCoroutine`.
    pub fn yield_current_coroutine(
        &mut self,
        co: Option<GcRef>,
        results: &[Value],
    ) -> VmResult<()> {
        let invalid = match co {
            None => true,
            Some(co) => co == self.state.main_thread() || self.co(co).caller.is_none(),
        };
        if invalid {
            return self.raise(
                co,
                "attempt to yield across metamethod/C-call boundary or from main thread",
                1,
            );
        }
        let co = co.expect("checked");
        let thread = self.co_mut(co);
        thread.yielded = true;
        thread.yield_values = results.to_vec();
        thread.status = CoStatus::Suspended;
        Err(VmSignal::Yield(RuntimeYieldSignal {
            nresults: results.len() as i32,
        }))
    }

    /// Resume a coroutine, mirroring `VM::resumeCoroutine`.
    pub fn resume_coroutine(
        &mut self,
        caller: Option<GcRef>,
        target: Option<GcRef>,
        args: &[Value],
    ) -> CallResult {
        let Some(target) = target else {
            let msg = "cannot resume nil coroutine";
            return CallResult::failure(msg, Value::String(self.state.intern_str(msg)), "");
        };

        let status = self.co(target).status;
        if status != CoStatus::Suspended {
            let msg = if status == CoStatus::Dead {
                "cannot resume dead coroutine"
            } else {
                "cannot resume non-suspended coroutine"
            };
            return CallResult::failure(msg, Value::String(self.state.intern_str(msg)), "");
        }

        let prev_current = self.state.current_thread;
        let prev_caller_status = caller
            .map(|c| self.co(c).status)
            .unwrap_or(CoStatus::Running);
        if let Some(caller) = caller {
            self.co_mut(caller).status = CoStatus::Normal;
        }
        {
            let t = self.co_mut(target);
            t.caller = caller;
            t.status = CoStatus::Running;
            t.yielded = false;
        }
        self.state.current_thread = Some(target);

        let mut res = CallResult::default();
        let mut terminal_status: Option<&'static str> = None;
        let mut terminal_args: Vec<Value> = Vec::new();

        let outcome: VmResult<()> = self.resume_body(target, caller, args);
        match outcome {
            Ok(()) => {
                let thread = self.co_mut(target);
                thread.status = CoStatus::Dead;
                self.state.close_upvals(target, 0);
                res.ok = true;
                res.yielded = false;
                let top = self.co(target).top;
                for i in 0..top {
                    res.values.push(self.get(target, i));
                }
                terminal_status = Some("finished");
                terminal_args = res.values.clone();
            }
            Err(VmSignal::Yield(_)) => {
                res.ok = true;
                res.yielded = true;
                let thread = self.co_mut(target);
                res.values = std::mem::take(&mut thread.yield_values);
            }
            Err(VmSignal::Error(err)) => {
                let thread = self.co_mut(target);
                thread.status = CoStatus::Dead;
                self.state.close_upvals(target, 0);
                let thread = self.co_mut(target);
                thread.has_error = true;
                thread.error_object = err.err_val;
                thread.last_traceback = err.traceback.clone();
                res.ok = false;
                res.error_value = err.err_val;
                res.error_message = err.message;
                res.traceback = err.traceback;
                terminal_status = Some("error");
                terminal_args.push(err.err_val);
            }
        }

        if let Some(t) = self.co_mut(target).caller.take() {
            let _ = t;
        }
        if let Some(caller) = caller {
            self.co_mut(caller).status = prev_caller_status;
        }
        self.state.current_thread = prev_current;

        if let Some(status) = terminal_status {
            let cbs: Vec<Value> = {
                let thread = self.co_mut(target);
                if thread.finally_callbacks.is_empty() {
                    Vec::new()
                } else {
                    std::mem::take(&mut thread.finally_callbacks)
                }
            };
            if !cbs.is_empty() {
                let cb_thread = caller.unwrap_or_else(|| self.state.main_thread());
                let mut cb_args = vec![Value::String(self.state.intern_str(status))];
                cb_args.extend(terminal_args);
                for cb in cbs.iter().rev() {
                    let _ = self.protected_call(Some(cb_thread), *cb, &cb_args, None);
                }
            }
        }
        res
    }

    fn resume_body(
        &mut self,
        target: GcRef,
        _caller: Option<GcRef>,
        args: &[Value],
    ) -> VmResult<()> {
        if self.co(target).frames.is_empty() {
            // Initial resume: stack[0] holds the entry callable.
            let entry_fn = self.get(target, 0);
            self.ensure(target, args.len() + 16);
            for (i, a) in args.iter().enumerate() {
                self.set(target, 1 + i, *a);
            }
            self.set_top(target, 1 + args.len());
            let _ = entry_fn;
            if self.prepare_or_invoke_call(target, 0, args.len() as i32, 0, -1, false)? {
                self.run_interpreter_loop(target, 0)?;
            }
        } else if self.co(target).preempted {
            self.co_mut(target).preempted = false;
            self.run_interpreter_loop(target, 0)?;
        } else {
            // Resuming from `coroutine.yield(...)`: the native yield frame is
            // still on top of the target's frame stack.
            let yield_frame = self.co_mut(target).frames.pop().expect("yield frame");
            let dst = yield_frame.ret_base;
            if yield_frame.num_wanted < 0 {
                self.ensure(target, dst + args.len() + 8);
                for (i, a) in args.iter().enumerate() {
                    self.set(target, dst + i, *a);
                }
                self.set_top(target, dst + args.len());
            } else {
                let wanted = yield_frame.num_wanted as usize;
                self.ensure(target, dst + wanted + 8);
                for i in 0..wanted {
                    let v = args.get(i).copied().unwrap_or(Value::Nil);
                    self.set(target, dst + i, v);
                }
                self.set_top(target, dst + wanted);
                if let Some(min_top) = self.caller_min_top(target) {
                    if self.top(target) < min_top {
                        self.set_top(target, min_top);
                    }
                }
            }
            self.run_interpreter_loop(target, 0)?;
        }
        Ok(())
    }
}
