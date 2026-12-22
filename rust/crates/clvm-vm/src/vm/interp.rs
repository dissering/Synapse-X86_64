//! The non-recursive bytecode interpreter loop, mirroring
//! `VM::runInterpreterLoop`.

use clvm_core::{CallFrame, GcRef, RelayKind, RuntimeYieldSignal, Value, VmSignal};

use crate::vm::{VmResult, VM};

impl VM<'_> {
    /// Run frames until the depth drops back to `stop_depth`.
    pub(crate) fn run_interpreter_loop(&mut self, co: GcRef, stop_depth: usize) -> VmResult<()> {
        let main = self.state.main_thread();
        let mut can_preempt = self.co(co).caller == Some(main);
        if can_preempt {
            let depth = stop_depth.min(self.frame_depth(co));
            for i in 0..depth {
                let f = &self.co(co).frames[i];
                if f.native.is_some() && !f.is_pcall_boundary && !f.is_relay_boundary {
                    can_preempt = false;
                }
            }
        }

        while self.frame_depth(co) > stop_depth {
            match self.exec_one(co, can_preempt) {
                Ok(()) => {
                    // Allocation over the sandbox limit records a deferred
                    // error (a Rust port cannot throw from a deep allocator);
                    // raise it at the next instruction boundary, which is
                    // where the C++ exception would have landed.
                    if let Some(err) = self.state.take_pending_error() {
                        self.handle_loop_error(co, stop_depth, err)?;
                    }
                }
                Err(VmSignal::Yield(y)) => return Err(VmSignal::Yield(y)),
                Err(VmSignal::Error(err)) => self.handle_loop_error(co, stop_depth, err)?,
            }
        }
        Ok(())
    }

    /// One iteration of the interpreter loop.
    fn exec_one(&mut self, co: GcRef, can_preempt: bool) -> VmResult<()> {
        // ---- boundary frames ------------------------------------------------
        let (is_relay, _relay_kind, is_pcall) = match self.frame(co) {
            Some(f) => (f.is_relay_boundary, f.relay_kind, f.is_pcall_boundary),
            None => return Ok(()),
        };
        let proto_ref = self.current_proto(co);
        if proto_ref.is_none() {
            if is_relay {
                let relay_frame = self.co_mut(co).frames.pop().expect("frame exists");
                let base = relay_frame.base;
                let top = self.top(co);
                let rets = self.collect_values(co, base, top.saturating_sub(base));
                let _ = self.finish_relay_call(co, relay_frame, rets)?;
                return Ok(());
            }
            if is_pcall {
                let boundary = self.co_mut(co).frames.pop().expect("frame exists");
                let base = boundary.base;
                let ret_count = self.top(co).saturating_sub(base);
                let mut rets = Vec::with_capacity(1 + ret_count);
                rets.push(Value::Boolean(true));
                rets.extend(self.collect_values(co, base, ret_count));
                let dst = boundary.ret_base;
                if boundary.num_wanted < 0 {
                    self.ensure(co, dst + rets.len() + 8);
                    self.write_values(co, dst, &rets);
                    self.set_top(co, dst + rets.len());
                } else {
                    let wanted = boundary.num_wanted as usize;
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
                return Ok(());
            }
            self.co_mut(co).frames.pop();
            return Ok(());
        }

        let proto = proto_ref.expect("checked");
        let pc = self.frame(co).map_or(0, |f| f.pc);
        let code_len = self.state.proto(proto).map_or(0, |p| p.code.len());
        if pc < 0 || pc as usize >= code_len {
            let base = self.base(co);
            self.finish_frame_return(co, base, 0);
            return Ok(());
        }

        // ---- sandbox budget ------------------------------------------------
        if self.state.sandbox.instruction_limit > 0 {
            self.state.sandbox.instructions_executed += 1;
            if self.state.sandbox.instructions_executed > self.state.sandbox.instruction_limit {
                return self.raise(Some(co), "instruction limit exceeded in sandbox", 1);
            }
        }
        if can_preempt && self.state.sandbox.slice_limit > 0 {
            self.state.sandbox.slice_executed += 1;
            if self.state.sandbox.slice_executed > self.state.sandbox.slice_limit {
                self.state.sandbox.slice_executed = 0;
                let thread = self.co_mut(co);
                thread.status = clvm_core::CoStatus::Suspended;
                thread.yielded = true;
                thread.preempted = true;
                thread.yield_values.clear();
                return Err(VmSignal::Yield(RuntimeYieldSignal { nresults: 0 }));
            }
        }

        // ---- debug hook ----------------------------------------------------
        let hook_active = self
            .co(co)
            .frames
            .iter()
            .any(|cf| cf.is_relay_boundary && cf.relay_kind == RelayKind::HookDone);
        let hook_fn = self.state.debug_hook_fn;
        if !hook_fn.is_nil() && !hook_active && !self.state.in_debug_hook {
            let mut fire = false;
            let mut event: &'static str = "";
            if self.state.debug_hook_count > 0 {
                self.state.debug_hook_counter += 1;
                if self.state.debug_hook_counter >= self.state.debug_hook_count {
                    self.state.debug_hook_counter = 0;
                    fire = true;
                    event = "count";
                }
            }
            let mask_has_line = self.state.debug_hook_mask.contains('l');
            let line = self
                .state
                .proto(proto)
                .and_then(|p| p.code.get(pc as usize))
                .map_or(0, |i| i.line);
            if mask_has_line {
                let changed = self.frame_mut(co).is_some_and(|f| f.last_hook_line != line);
                if changed {
                    if let Some(f) = self.frame_mut(co) {
                        f.last_hook_line = line;
                    }
                    if !fire {
                        fire = true;
                        event = "line";
                    }
                }
            }
            if fire {
                let mut hook_args = vec![Value::String(self.state.intern_str(event))];
                if mask_has_line && event.starts_with('l') {
                    hook_args.push(Value::Number(line as f64));
                }
                let hook_top = self.call_base_for_current_frame(co);
                self.set_top(co, hook_top);
                let mut relay = CallFrame::default();
                relay.is_relay_boundary = true;
                relay.relay_kind = RelayKind::HookDone;
                relay.relay_saved_top = hook_top;
                relay.base = hook_top;
                self.co_mut(co).frames.push(relay);
                match self.protected_call(Some(co), hook_fn, &hook_args, None) {
                    Ok(_) => {
                        let still_relay = self.frame(co).is_some_and(|f| {
                            f.is_relay_boundary && f.relay_kind == RelayKind::HookDone
                        });
                        if still_relay {
                            self.co_mut(co).frames.pop();
                        }
                        self.set_top(co, hook_top);
                        return Ok(());
                    }
                    Err(VmSignal::Yield(y)) => return Err(VmSignal::Yield(y)),
                    Err(VmSignal::Error(e)) => {
                        let still_relay = self.frame(co).is_some_and(|f| {
                            f.is_relay_boundary && f.relay_kind == RelayKind::HookDone
                        });
                        if still_relay {
                            self.co_mut(co).frames.pop();
                        }
                        self.set_top(co, hook_top);
                        return Err(VmSignal::Error(e));
                    }
                }
            }
        }

        // ---- fetch & dispatch ----------------------------------------------
        let ins = self
            .state
            .proto(proto)
            .and_then(|p| p.code.get(pc as usize))
            .copied()
            .expect("pc checked above");
        if let Some(f) = self.frame_mut(co) {
            f.pc += 1;
        }
        let base = self.base(co);
        let needed = base
            + self
                .state
                .proto(proto)
                .map_or(0, |p| p.max_stack_size.max(0) as usize)
            + 8;
        if self.co(co).stack.len() < needed {
            self.ensure(co, needed);
        }
        self.exec_instruction(co, proto, ins)
    }
}
