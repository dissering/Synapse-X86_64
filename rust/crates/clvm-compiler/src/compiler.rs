//! Bytecode compiler, mirroring `BytecodeCompiler` from
//! `CLVM/Compiler/src/clvm_compiler.cpp`.

use std::collections::HashMap;
use std::hash::{Hash, Hasher};

use clvm_core::{
    value_hash, CompileError, Instruction, LocalDebugInfo, Op, UpvalDesc, VMState, Value,
};
use clvm_parser::{
    BinOp, BindingKind, Block, Expr, ExprKind, FuncBody, LocalVarDecl, Stmt, StmtKind, UnOp,
};

use crate::fold::optimize_ast_constants;
use crate::resolver::ScopeResolver;

/// Patch lists for one loop, mirroring `clvm::LoopPatchContext`.
///
/// The C++ struct also carries an unused `scopeDepth` field; it has no
/// behaviour, so it is omitted here.
#[derive(Clone, Debug, Default)]
struct LoopPatchContext {
    first_local_reg_at_loop_entry: i32,
    has_captured_locals_in_loop: bool,
    break_jumps: Vec<i32>,
    continue_jumps: Vec<i32>,
}

/// One block's local-register tracking, mirroring `clvm::BlockScopeTrack`.
#[derive(Clone, Debug, Default)]
struct BlockScopeTrack {
    first_reg: i32,
    local_count: i32,
    any_captured: bool,
}

/// Constant-pool key with the C++ `ConstKeyHash`/`ConstKeyEqual` semantics:
/// numbers compare by bit pattern, everything else by raw value equality.
#[derive(Clone, Copy, Debug)]
struct ConstKey(Value);

impl PartialEq for ConstKey {
    fn eq(&self, other: &Self) -> bool {
        if self.0.val_type() != other.0.val_type() {
            return false;
        }
        match (self.0, other.0) {
            (Value::Number(a), Value::Number(b)) => a.to_bits() == b.to_bits(),
            _ => self.0.raw_equal(other.0),
        }
    }
}

impl Eq for ConstKey {}

impl Hash for ConstKey {
    fn hash<H: Hasher>(&self, state: &mut H) {
        match self.0 {
            Value::Number(n) => state.write_u64(n.to_bits() ^ 0x9e37_79b9_7f4a_7c15),
            _ => state.write_u64(value_hash(&self.0)),
        }
    }
}

/// Per-function compiler state, mirroring `clvm::FuncCompiler`.
struct FuncCompiler {
    proto: clvm_core::GcRef,
    free_reg: i32,
    active_local_count: i32,
    captured_local_count: i32,
    slot_to_reg: HashMap<i32, i32>,
    slot_captured: HashMap<i32, bool>,
    const_map: HashMap<ConstKey, i32>,
    block_stack: Vec<BlockScopeTrack>,
    loop_stack: Vec<LoopPatchContext>,
}

impl FuncCompiler {
    fn new(proto: clvm_core::GcRef) -> Self {
        Self {
            proto,
            free_reg: 0,
            active_local_count: 0,
            captured_local_count: 0,
            slot_to_reg: HashMap::new(),
            slot_captured: HashMap::new(),
            const_map: HashMap::new(),
            block_stack: Vec::new(),
            loop_stack: Vec::new(),
        }
    }
}

/// AST to register-bytecode compiler, mirroring `clvm::BytecodeCompiler`.
pub struct BytecodeCompiler<'a> {
    vm: &'a mut VMState,
    chunk: String,
    fc_stack: Vec<FuncCompiler>,
}

impl<'a> BytecodeCompiler<'a> {
    /// Build a compiler for `vm`, reporting against `chunk_name`.
    pub fn new(vm: &'a mut VMState, chunk_name: &str) -> Self {
        // Luau chunk ids carry a one-byte prefix ('=' literal name, '@' file);
        // diagnostics report the name without it.
        let chunk = match chunk_name.as_bytes().first() {
            Some(b'=') | Some(b'@') => chunk_name[1..].to_string(),
            _ => chunk_name.to_string(),
        };
        Self {
            vm,
            chunk,
            fc_stack: Vec::new(),
        }
    }

    /// Chunk name without its prefix.
    pub fn chunk(&self) -> &str {
        &self.chunk
    }

    fn fc(&mut self) -> &mut FuncCompiler {
        self.fc_stack
            .last_mut()
            .expect("a function is being compiled")
    }

    fn fc_ref(&self) -> &FuncCompiler {
        self.fc_stack.last().expect("a function is being compiled")
    }

    fn malformed(&self, line: i32) -> CompileError {
        CompileError::new(self.chunk.clone(), line, "malformed AST")
    }

    fn need<'e, T>(&self, value: Option<&'e T>, line: i32) -> Result<&'e T, CompileError> {
        value.ok_or_else(|| self.malformed(line))
    }

    // ========================================================================
    // Entry points
    // ========================================================================

    /// Parse, resolve and compile a source chunk.
    pub fn compile_source(&mut self, source: &str) -> Result<clvm_core::GcRef, CompileError> {
        let mut ast =
            clvm_parser::Parser::parse_source(source, &self.chunk).map_err(|e| CompileError {
                chunk: e.chunk,
                line: e.line,
                message: e.message,
            })?;
        let mut resolver = ScopeResolver::new(&self.chunk);
        resolver.resolve_chunk(&mut ast)?;
        let proto = self.compile_ast(&mut ast)?;
        // A sandbox memory failure during compilation is reported as a
        // compile error, since the C++ RuntimeErrorSignal would escape the
        // compiler too.
        if let Some(err) = self.vm.take_pending_error() {
            return Err(CompileError::new(self.chunk.clone(), 1, err.message));
        }
        Ok(proto)
    }

    /// Fold constants and compile an already parsed chunk.
    pub fn compile_ast(&mut self, root: &mut FuncBody) -> Result<clvm_core::GcRef, CompileError> {
        optimize_ast_constants(root);
        self.compile_function_body(root)
    }

    // ========================================================================
    // Register allocation & constant pool
    // ========================================================================

    fn alloc_reg(&mut self) -> i32 {
        let (reg, free) = {
            let fc = self.fc();
            let reg = fc.free_reg;
            fc.free_reg += 1;
            (reg, fc.free_reg)
        };
        let proto = self.fc_ref().proto;
        let p = self.vm.proto_mut(proto).expect("proto slot");
        if free > p.max_stack_size {
            p.max_stack_size = free;
        }
        reg
    }

    fn alloc_regs(&mut self, count: i32) -> i32 {
        let (base, free) = {
            let fc = self.fc();
            let base = fc.free_reg;
            fc.free_reg += count;
            (base, fc.free_reg)
        };
        let proto = self.fc_ref().proto;
        let p = self.vm.proto_mut(proto).expect("proto slot");
        if free > p.max_stack_size {
            p.max_stack_size = free;
        }
        base
    }

    fn free_reg_to(&mut self, reg: i32) {
        let fc = self.fc();
        fc.free_reg = if reg < fc.active_local_count {
            fc.active_local_count
        } else {
            reg
        };
    }

    fn bind_local_slot(&mut self, decl: &LocalVarDecl) -> i32 {
        let reg = self.alloc_reg();
        {
            let fc = self.fc();
            fc.slot_to_reg.insert(decl.resolved_slot, reg);
            fc.slot_captured
                .insert(decl.resolved_slot, decl.is_captured);
            if decl.is_captured {
                fc.captured_local_count += 1;
            }
            fc.active_local_count = fc.active_local_count.max(reg + 1);
            if let Some(block) = fc.block_stack.last_mut() {
                block.local_count += 1;
                if decl.is_captured {
                    block.any_captured = true;
                }
            }
            if decl.is_captured {
                if let Some(loop_ctx) = fc.loop_stack.last_mut() {
                    loop_ctx.has_captured_locals_in_loop = true;
                }
            }
        }
        let start_pc = self.current_pc();
        let proto = self.fc_ref().proto;
        let p = self.vm.proto_mut(proto).expect("proto slot");
        p.debug_locals.push(LocalDebugInfo {
            name: String::from_utf8_lossy(&decl.name).into_owned(),
            reg,
            start_pc,
            end_pc: -1,
        });
        reg
    }

    fn enter_block_scope(&mut self) {
        let first = self.fc().active_local_count;
        self.fc().block_stack.push(BlockScopeTrack {
            first_reg: first,
            local_count: 0,
            any_captured: false,
        });
    }

    fn leave_block_scope(&mut self, line: i32) {
        let Some(track) = self.fc().block_stack.pop() else {
            return;
        };

        let pc = self.current_pc();
        let proto = self.fc_ref().proto;
        let p = self.vm.proto_mut(proto).expect("proto slot");
        for dl in p.debug_locals.iter_mut().rev() {
            if dl.reg >= track.first_reg {
                if dl.end_pc < 0 {
                    dl.end_pc = pc;
                }
            } else {
                break;
            }
        }

        if track.any_captured {
            self.emit(Op::CloseUpvals, track.first_reg, 0, 0, line);
        }

        let fc = self.fc();
        fc.active_local_count = track.first_reg;
        fc.free_reg = track.first_reg;
    }

    fn range_has_captured_locals(&self, from_reg: i32) -> bool {
        let fc = self.fc_ref();
        if fc.captured_local_count == 0 {
            return false;
        }
        for (&slot, &reg) in &fc.slot_to_reg {
            if reg >= from_reg && fc.slot_captured.get(&slot).copied().unwrap_or(false) {
                return true;
            }
        }
        false
    }

    fn add_constant(&mut self, v: Value) -> i32 {
        if let Some(&idx) = self.fc_ref().const_map.get(&ConstKey(v)) {
            return idx;
        }
        let idx = {
            let proto = self.fc_ref().proto;
            let p = self.vm.proto_mut(proto).expect("proto slot");
            let idx = p.k.len() as i32;
            p.k.push(v);
            idx
        };
        self.fc().const_map.insert(ConstKey(v), idx);
        let proto = self.fc_ref().proto;
        self.vm.write_barrier_val(proto, v);
        idx
    }

    fn add_string_constant(&mut self, sv: &[u8]) -> i32 {
        let s = self.vm.intern_string(sv);
        self.add_constant(Value::String(s))
    }

    fn add_global_constant(&mut self, sv: &[u8]) -> i32 {
        let proto = self.fc_ref().proto;
        let prev_size = self.vm.proto(proto).map_or(0, |p| p.k.len());
        let idx = self.add_string_constant(sv);
        let new_size = self.vm.proto(proto).map_or(0, |p| p.k.len());
        if new_size > prev_size {
            // Reserve a trailing nil import slot right after each new global
            // constant, exactly like the C++ compiler.
            let p = self.vm.proto_mut(proto).expect("proto slot");
            p.k.push(Value::Nil);
        }
        idx
    }

    fn add_number_constant(&mut self, n: f64) -> i32 {
        self.add_constant(Value::Number(n))
    }

    // ========================================================================
    // Instruction helpers
    // ========================================================================

    fn current_pc(&self) -> i32 {
        let proto = self.fc_ref().proto;
        self.vm.proto(proto).map_or(0, |p| p.code.len() as i32)
    }

    fn emit(&mut self, op: Op, a: i32, b: i32, c: i32, line: i32) -> i32 {
        let proto = self.fc_ref().proto;
        let p = self.vm.proto_mut(proto).expect("proto slot");
        let pc = p.code.len() as i32;
        p.code.push(Instruction::new(op, a, b, c, line));
        pc
    }

    fn emit_jump(&mut self, jmp_op: Op, a: i32, line: i32) -> i32 {
        self.emit(jmp_op, a, 0, 0, line)
    }

    fn patch_jump(&mut self, jmp_pc: i32, target_pc: i32) {
        let offset = target_pc - (jmp_pc + 1);
        let proto = self.fc_ref().proto;
        let p = self.vm.proto_mut(proto).expect("proto slot");
        if let Some(ins) = p.code.get_mut(jmp_pc as usize) {
            if ins.op == Op::AndTest || ins.op == Op::OrTest {
                ins.c = offset;
            } else {
                ins.b = offset;
            }
        }
    }

    fn patch_jump_to_here(&mut self, jmp_pc: i32) {
        let here = self.current_pc();
        self.patch_jump(jmp_pc, here);
    }

    // ========================================================================
    // Function & block compilation
    // ========================================================================

    /// Compile one function body into a fresh prototype.
    pub fn compile_function_body(
        &mut self,
        fn_body: &FuncBody,
    ) -> Result<clvm_core::GcRef, CompileError> {
        let proto = self.vm.new_proto();
        self.vm.push_temp_root(proto);

        {
            let num_params = fn_body.params.len() as i32;
            let p = self.vm.proto_mut(proto).expect("fresh proto");
            p.debug_name = String::from_utf8_lossy(&fn_body.debug_name).into_owned();
            p.source_name = self.chunk.clone();
            p.line_defined = fn_body.line_defined;
            p.num_params = num_params;
            p.is_vararg = fn_body.is_vararg;
            p.max_stack_size = std::cmp::max(2, num_params + 2);
        }

        self.fc_stack.push(FuncCompiler::new(proto));
        self.enter_block_scope();
        for param in &fn_body.params {
            self.bind_local_slot(param);
        }

        // Resolved upvalue descriptors: convert parent local slots to the
        // parent's register index.
        let parent_idx = self.fc_stack.len().checked_sub(2);
        for uv in &fn_body.resolved_upvals {
            let mut desc = UpvalDesc {
                name: String::from_utf8_lossy(&uv.name).into_owned(),
                in_stack: uv.in_stack,
                index: uv.index,
            };
            if desc.in_stack {
                if let Some(parent) = parent_idx.and_then(|i| self.fc_stack.get(i)) {
                    if let Some(&reg) = parent.slot_to_reg.get(&desc.index) {
                        desc.index = reg;
                    }
                }
            }
            let p = self.vm.proto_mut(proto).expect("proto slot");
            p.upvals.push(desc);
        }

        if let Some(body) = fn_body.body.as_ref() {
            for st in &body.stmts {
                self.compile_stmt(st)?;
            }
        }

        self.leave_block_scope(fn_body.last_line_defined);
        self.emit(Op::Return, 0, 1, 0, fn_body.last_line_defined);

        self.fc_stack.pop();
        self.vm.pop_temp_root(1);
        Ok(proto)
    }

    /// Compile a block in its own scope.
    pub fn compile_block(&mut self, blk: &Block) -> Result<(), CompileError> {
        self.enter_block_scope();
        for st in &blk.stmts {
            self.compile_stmt(st)?;
        }
        self.leave_block_scope(blk.line);
        Ok(())
    }

    /// Compile one statement.
    pub fn compile_stmt(&mut self, st: &Stmt) -> Result<(), CompileError> {
        let saved_free = self.fc_ref().free_reg;
        match st.kind {
            StmtKind::LocalDecl => self.compile_local_decl(st)?,
            StmtKind::LocalFunc => self.compile_local_func(st)?,
            StmtKind::FuncDecl => self.compile_func_decl(st)?,
            StmtKind::Assign => self.compile_assign(st)?,
            StmtKind::CompoundAssign => self.compile_compound_assign(st)?,
            StmtKind::ExprStmt => self.compile_expr_stmt(st)?,
            StmtKind::IfStmt => self.compile_if_stmt(st)?,
            StmtKind::WhileStmt => self.compile_while_stmt(st)?,
            StmtKind::RepeatStmt => self.compile_repeat_stmt(st)?,
            StmtKind::NumericFor => self.compile_numeric_for(st)?,
            StmtKind::GenericFor => self.compile_generic_for(st)?,
            StmtKind::DoBlock => self.compile_do_block(st)?,
            StmtKind::BreakStmt => self.compile_break_stmt(st)?,
            StmtKind::ContinueStmt => self.compile_continue_stmt(st)?,
            StmtKind::ReturnStmt => self.compile_return_stmt(st)?,
            StmtKind::TypeDecl => {}
        }
        self.free_reg_to(saved_free);
        Ok(())
    }

    fn compile_local_decl(&mut self, st: &Stmt) -> Result<(), CompileError> {
        let n_vars = st.vars.len() as i32;
        let base_reg = self.fc_ref().free_reg;
        self.alloc_regs(n_vars);

        if st.init_exprs.is_empty() {
            self.emit(Op::LoadNil, base_reg, n_vars - 1, 0, st.line);
        } else {
            self.compile_expr_list(&st.init_exprs, base_reg, n_vars)?;
        }

        self.fc().free_reg = base_reg;
        for v in &st.vars {
            self.bind_local_slot(v);
        }
        Ok(())
    }

    fn compile_local_func(&mut self, st: &Stmt) -> Result<(), CompileError> {
        let func_reg = self.bind_local_slot(&st.local_func_var);
        self.emit(Op::LoadNil, func_reg, 0, 0, st.line);

        let fb = self.need(st.func_body.as_ref(), st.line)?;
        let child = self.compile_function_body(fb)?;
        let proto_idx = {
            let proto = self.fc_ref().proto;
            let p = self.vm.proto_mut(proto).expect("proto slot");
            let idx = p.protos.len() as i32;
            p.protos.push(child);
            idx
        };
        let proto = self.fc_ref().proto;
        self.vm.write_barrier(proto, child);
        self.emit(Op::Closure, func_reg, proto_idx, 0, st.line);
        Ok(())
    }

    fn compile_func_decl(&mut self, st: &Stmt) -> Result<(), CompileError> {
        let fb = self.need(st.func_body.as_ref(), st.line)?;
        let child = self.compile_function_body(fb)?;
        let proto_idx = {
            let proto = self.fc_ref().proto;
            let p = self.vm.proto_mut(proto).expect("proto slot");
            let idx = p.protos.len() as i32;
            p.protos.push(child);
            idx
        };
        let proto = self.fc_ref().proto;
        self.vm.write_barrier(proto, child);

        let closure_reg = self.alloc_reg();
        self.emit(Op::Closure, closure_reg, proto_idx, 0, st.line);

        if st.func_name_path.len() == 1 && st.method_name.is_empty() {
            let root_name = &st.func_name_path[0];
            match st.func_root_resolved.kind {
                BindingKind::Local => {
                    let dst = self
                        .fc_ref()
                        .slot_to_reg
                        .get(&st.func_root_resolved.slot)
                        .copied()
                        .unwrap_or(0);
                    self.emit(Op::Move, dst, closure_reg, 0, st.line);
                }
                BindingKind::Upvalue => {
                    self.emit(
                        Op::SetUpval,
                        closure_reg,
                        st.func_root_resolved.slot,
                        0,
                        st.line,
                    );
                }
                _ => {
                    let k_idx = self.add_string_constant(root_name);
                    self.emit(Op::SetGlobal, closure_reg, k_idx, 0, st.line);
                }
            }
            return Ok(());
        }

        // Dotted / method path: `function a.b.c:m()`.
        let root_name = st.func_name_path[0].clone();
        let obj_reg = self.alloc_reg();
        match st.func_root_resolved.kind {
            BindingKind::Local => {
                let src = self
                    .fc_ref()
                    .slot_to_reg
                    .get(&st.func_root_resolved.slot)
                    .copied()
                    .unwrap_or(0);
                self.emit(Op::Move, obj_reg, src, 0, st.line);
            }
            BindingKind::Upvalue => {
                self.emit(
                    Op::GetUpval,
                    obj_reg,
                    st.func_root_resolved.slot,
                    0,
                    st.line,
                );
            }
            _ => {
                let k_idx = self.add_string_constant(&root_name);
                self.emit(Op::GetGlobal, obj_reg, k_idx, 0, st.line);
            }
        }

        let path_len = st.func_name_path.len();
        let intermediate_end = if st.method_name.is_empty() {
            path_len - 1
        } else {
            path_len
        };
        for i in 1..intermediate_end {
            let name = st.func_name_path[i].clone();
            let fk = self.add_string_constant(&name);
            self.emit(Op::GetField, obj_reg, obj_reg, fk, st.line);
        }

        let final_field = if st.method_name.is_empty() {
            st.func_name_path.last().cloned().unwrap_or_default()
        } else {
            st.method_name.clone()
        };
        let final_k = self.add_string_constant(&final_field);
        self.emit(Op::SetField, obj_reg, final_k, closure_reg, st.line);
        Ok(())
    }

    fn compile_assign(&mut self, st: &Stmt) -> Result<(), CompileError> {
        struct PreparedTarget<'e> {
            expr: &'e Expr,
            base_reg: i32,
            key_reg: i32,
            field_k: i32,
        }

        let n_targets = st.targets.len() as i32;
        let mut prep: Vec<PreparedTarget<'_>> = Vec::with_capacity(st.targets.len());

        // Step 1: evaluate LHS receivers and index expressions left to right.
        for t in &st.targets {
            let mut pt = PreparedTarget {
                expr: t,
                base_reg: -1,
                key_reg: -1,
                field_k: -1,
            };
            match t.kind {
                ExprKind::Index => {
                    pt.base_reg = self.alloc_reg();
                    let base = self.need(t.base_expr.as_deref(), t.line)?;
                    self.compile_expr_to_reg(base, pt.base_reg)?;
                    pt.key_reg = self.alloc_reg();
                    let key = self.need(t.index_expr.as_deref(), t.line)?;
                    self.compile_expr_to_reg(key, pt.key_reg)?;
                }
                ExprKind::Field => {
                    pt.base_reg = self.alloc_reg();
                    let base = self.need(t.base_expr.as_deref(), t.line)?;
                    self.compile_expr_to_reg(base, pt.base_reg)?;
                    pt.field_k = self.add_string_constant(&t.member_name);
                }
                _ => {}
            }
            prep.push(pt);
        }

        // Step 2: evaluate all RHS expressions into fresh temporary registers.
        let val_base = self.alloc_regs(n_targets);
        self.compile_expr_list(&st.init_exprs, val_base, n_targets)?;

        // Step 3: store values into targets.
        for (i, pt) in prep.iter().enumerate() {
            let val_reg = val_base + i as i32;
            let t = pt.expr;
            match t.kind {
                ExprKind::Ident => match t.resolved.kind {
                    BindingKind::Local => {
                        let dst = self
                            .fc_ref()
                            .slot_to_reg
                            .get(&t.resolved.slot)
                            .copied()
                            .unwrap_or(0);
                        if dst != val_reg {
                            self.emit(Op::Move, dst, val_reg, 0, st.line);
                        }
                    }
                    BindingKind::Upvalue => {
                        self.emit(Op::SetUpval, val_reg, t.resolved.slot, 0, st.line);
                    }
                    _ => {
                        let k_idx = self.add_string_constant(&t.name);
                        self.emit(Op::SetGlobal, val_reg, k_idx, 0, st.line);
                    }
                },
                ExprKind::Index => {
                    self.emit(Op::SetTable, pt.base_reg, pt.key_reg, val_reg, st.line);
                }
                ExprKind::Field => {
                    self.emit(Op::SetField, pt.base_reg, pt.field_k, val_reg, st.line);
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn emit_compound_binop(&mut self, op: BinOp, dst: i32, lhs: i32, rhs: i32, line: i32) {
        match op {
            BinOp::Add => {
                self.emit(Op::Add, dst, lhs, rhs, line);
            }
            BinOp::Sub => {
                self.emit(Op::Sub, dst, lhs, rhs, line);
            }
            BinOp::Mul => {
                self.emit(Op::Mul, dst, lhs, rhs, line);
            }
            BinOp::Div => {
                self.emit(Op::Div, dst, lhs, rhs, line);
            }
            BinOp::IDiv => {
                self.emit(Op::IDiv, dst, lhs, rhs, line);
            }
            BinOp::Mod => {
                self.emit(Op::Mod, dst, lhs, rhs, line);
            }
            BinOp::Pow => {
                self.emit(Op::Pow, dst, lhs, rhs, line);
            }
            BinOp::Concat => {
                // CONCAT requires consecutive registers R[B]..R[C].
                let c_base = self.alloc_regs(2);
                self.emit(Op::Move, c_base, lhs, 0, line);
                self.emit(Op::Move, c_base + 1, rhs, 0, line);
                self.emit(Op::Concat, dst, c_base, c_base + 1, line);
                self.free_reg_to(c_base);
            }
            _ => {}
        }
    }

    fn compile_compound_assign(&mut self, st: &Stmt) -> Result<(), CompileError> {
        let Some(t) = st.compound_target.as_deref() else {
            return Ok(());
        };
        let op = st.compound_op;

        match t.kind {
            ExprKind::Ident => match t.resolved.kind {
                BindingKind::Local => {
                    let dst = self
                        .fc_ref()
                        .slot_to_reg
                        .get(&t.resolved.slot)
                        .copied()
                        .unwrap_or(0);
                    let rhs_reg = self.alloc_reg();
                    let value = self.need(st.compound_value.as_deref(), st.line)?;
                    self.compile_expr_to_reg(value, rhs_reg)?;
                    self.emit_compound_binop(op, dst, dst, rhs_reg, st.line);
                }
                BindingKind::Upvalue => {
                    let cur_reg = self.alloc_reg();
                    self.emit(Op::GetUpval, cur_reg, t.resolved.slot, 0, st.line);
                    let rhs_reg = self.alloc_reg();
                    let value = self.need(st.compound_value.as_deref(), st.line)?;
                    self.compile_expr_to_reg(value, rhs_reg)?;
                    self.emit_compound_binop(op, cur_reg, cur_reg, rhs_reg, st.line);
                    self.emit(Op::SetUpval, cur_reg, t.resolved.slot, 0, st.line);
                }
                _ => {
                    let k_idx = self.add_string_constant(&t.name);
                    let cur_reg = self.alloc_reg();
                    self.emit(Op::GetGlobal, cur_reg, k_idx, 0, st.line);
                    let rhs_reg = self.alloc_reg();
                    let value = self.need(st.compound_value.as_deref(), st.line)?;
                    self.compile_expr_to_reg(value, rhs_reg)?;
                    self.emit_compound_binop(op, cur_reg, cur_reg, rhs_reg, st.line);
                    self.emit(Op::SetGlobal, cur_reg, k_idx, 0, st.line);
                }
            },
            ExprKind::Field => {
                let base_reg = self.alloc_reg();
                let base = self.need(t.base_expr.as_deref(), st.line)?;
                self.compile_expr_to_reg(base, base_reg)?;
                let fk = self.add_string_constant(&t.member_name);

                let rhs_reg = self.alloc_reg();
                let value = self.need(st.compound_value.as_deref(), st.line)?;
                self.compile_expr_to_reg(value, rhs_reg)?;

                let cur_reg = self.alloc_reg();
                self.emit(Op::GetField, cur_reg, base_reg, fk, st.line);
                self.emit_compound_binop(op, cur_reg, cur_reg, rhs_reg, st.line);
                self.emit(Op::SetField, base_reg, fk, cur_reg, st.line);
            }
            ExprKind::Index => {
                let base_reg = self.alloc_reg();
                let base = self.need(t.base_expr.as_deref(), st.line)?;
                self.compile_expr_to_reg(base, base_reg)?;
                let key_reg = self.alloc_reg();
                let key = self.need(t.index_expr.as_deref(), st.line)?;
                self.compile_expr_to_reg(key, key_reg)?;

                let rhs_reg = self.alloc_reg();
                let value = self.need(st.compound_value.as_deref(), st.line)?;
                self.compile_expr_to_reg(value, rhs_reg)?;

                let cur_reg = self.alloc_reg();
                self.emit(Op::GetTable, cur_reg, base_reg, key_reg, st.line);
                self.emit_compound_binop(op, cur_reg, cur_reg, rhs_reg, st.line);
                self.emit(Op::SetTable, base_reg, key_reg, cur_reg, st.line);
            }
            _ => {}
        }
        Ok(())
    }

    fn compile_expr_stmt(&mut self, st: &Stmt) -> Result<(), CompileError> {
        let Some(call) = st.call_expr.as_deref() else {
            return Ok(());
        };
        let base = self.alloc_reg();
        self.compile_call_expr(call, base, 0, false)?;
        self.free_reg_to(base);
        Ok(())
    }

    fn compile_if_stmt(&mut self, st: &Stmt) -> Result<(), CompileError> {
        let mut end_jumps: Vec<i32> = Vec::new();

        let cond = self.need(st.condition.as_deref(), st.line)?;
        let cond_reg = self.alloc_reg();
        self.compile_expr_to_reg(cond, cond_reg)?;
        let false_jmp = self.emit_jump(Op::JmpFalse, cond_reg, st.line);
        self.free_reg_to(cond_reg);

        let then_block = self.need(st.then_block.as_deref(), st.line)?;
        self.compile_block(then_block)?;
        if !st.else_if_branches.is_empty() || st.else_block.is_some() {
            end_jumps.push(self.emit_jump(Op::Jmp, 0, st.line));
        }
        self.patch_jump_to_here(false_jmp);

        for (i, br) in st.else_if_branches.iter().enumerate() {
            let cond = self.need(br.condition.as_deref(), br.line)?;
            let br_cond_reg = self.alloc_reg();
            self.compile_expr_to_reg(cond, br_cond_reg)?;
            let br_false = self.emit_jump(Op::JmpFalse, br_cond_reg, br.line);
            self.free_reg_to(br_cond_reg);

            let block = self.need(br.then_block.as_deref(), br.line)?;
            self.compile_block(block)?;
            if i + 1 < st.else_if_branches.len() || st.else_block.is_some() {
                end_jumps.push(self.emit_jump(Op::Jmp, 0, br.line));
            }
            self.patch_jump_to_here(br_false);
        }

        if let Some(else_block) = st.else_block.as_deref() {
            self.compile_block(else_block)?;
        }

        for ej in end_jumps {
            self.patch_jump_to_here(ej);
        }
        Ok(())
    }

    fn compile_while_stmt(&mut self, st: &Stmt) -> Result<(), CompileError> {
        let loop_top = self.current_pc();

        let cond = self.need(st.condition.as_deref(), st.line)?;
        let cond_reg = self.alloc_reg();
        self.compile_expr_to_reg(cond, cond_reg)?;
        let exit_jmp = self.emit_jump(Op::JmpFalse, cond_reg, st.line);
        self.free_reg_to(cond_reg);

        let first_local = self.fc_ref().active_local_count;
        self.fc().loop_stack.push(LoopPatchContext {
            first_local_reg_at_loop_entry: first_local,
            ..Default::default()
        });

        let body = self.need(st.loop_body.as_deref(), st.line)?;
        self.compile_block(body)?;

        let finished = self.fc().loop_stack.pop().unwrap_or_default();
        for cj in finished.continue_jumps {
            self.patch_jump(cj, loop_top);
        }

        let back_jmp = self.emit_jump(Op::Jmp, 0, st.line);
        self.patch_jump(back_jmp, loop_top);

        self.patch_jump_to_here(exit_jmp);
        for bj in finished.break_jumps {
            self.patch_jump_to_here(bj);
        }
        Ok(())
    }

    fn compile_repeat_stmt(&mut self, st: &Stmt) -> Result<(), CompileError> {
        let loop_top = self.current_pc();

        let first_local = self.fc_ref().active_local_count;
        self.fc().loop_stack.push(LoopPatchContext {
            first_local_reg_at_loop_entry: first_local,
            ..Default::default()
        });

        // `repeat ... until cond` shares one scope for body and condition.
        self.enter_block_scope();
        if let Some(body) = st.loop_body.as_deref() {
            for inner in &body.stmts {
                self.compile_stmt(inner)?;
            }
        }

        let finished = self.fc().loop_stack.pop().unwrap_or_default();

        // `continue` inside repeat-until jumps to the condition.
        let cond_start = self.current_pc();
        for cj in finished.continue_jumps {
            self.patch_jump(cj, cond_start);
        }

        let cond = self.need(st.condition.as_deref(), st.line)?;
        let cond_reg = self.alloc_reg();
        self.compile_expr_to_reg(cond, cond_reg)?;
        let cond_true_exit = self.emit_jump(Op::JmpTrue, cond_reg, st.line);
        self.free_reg_to(cond_reg);

        // If the condition is false, close upvalues created this iteration
        // before looping back.
        let captured = self
            .fc_ref()
            .block_stack
            .last()
            .map(|b| (b.any_captured, b.first_reg));
        if let Some((true, first_reg)) = captured {
            self.emit(Op::CloseUpvals, first_reg, 0, 0, st.line);
        }
        let loop_back = self.emit_jump(Op::Jmp, 0, st.line);
        self.patch_jump(loop_back, loop_top);

        self.patch_jump_to_here(cond_true_exit);
        self.leave_block_scope(st.line);

        for bj in finished.break_jumps {
            self.patch_jump_to_here(bj);
        }
        Ok(())
    }

    fn compile_numeric_for(&mut self, st: &Stmt) -> Result<(), CompileError> {
        self.enter_block_scope();

        // R[base] = index, R[base+1] = limit, R[base+2] = step.
        let ctrl_base = self.alloc_regs(3);
        self.fc().active_local_count = ctrl_base + 3;

        let start = self.need(st.for_start.as_deref(), st.line)?;
        self.compile_expr_to_reg(start, ctrl_base)?;
        let limit = self.need(st.for_limit.as_deref(), st.line)?;
        self.compile_expr_to_reg(limit, ctrl_base + 1)?;
        if let Some(step) = st.for_step.as_deref() {
            self.compile_expr_to_reg(step, ctrl_base + 2)?;
        } else {
            self.emit(Op::LoadInt, ctrl_base + 2, 1, 0, st.line);
        }

        // The user loop variable lives at R[ctrlBase + 3].
        let _var_reg = self.bind_local_slot(&st.num_for_var);

        let prep_pc = self.emit(Op::ForPrep, ctrl_base, 0, 0, st.line);
        let body_start = self.current_pc();

        self.fc().loop_stack.push(LoopPatchContext {
            first_local_reg_at_loop_entry: ctrl_base + 3,
            ..Default::default()
        });

        self.enter_block_scope();
        if let Some(body) = st.loop_body.as_deref() {
            for inner in &body.stmts {
                self.compile_stmt(inner)?;
            }
        }
        self.leave_block_scope(st.line);

        let finished = self.fc().loop_stack.pop().unwrap_or_default();
        let step_target = self.current_pc();
        for cj in finished.continue_jumps {
            self.patch_jump(cj, step_target);
        }

        // Close the loop variable if a closure captured it.
        if st.num_for_var.is_captured {
            self.emit(Op::CloseUpvals, ctrl_base + 3, 0, 0, st.line);
        }

        let loop_pc = self.emit(Op::ForLoop, ctrl_base, 0, 0, st.line);
        self.patch_jump(loop_pc, body_start);
        self.patch_jump_to_here(prep_pc);

        for bj in finished.break_jumps {
            self.patch_jump_to_here(bj);
        }

        self.leave_block_scope(st.line);
        Ok(())
    }

    fn compile_generic_for(&mut self, st: &Stmt) -> Result<(), CompileError> {
        self.enter_block_scope();

        // R[ctrlBase] = generator, +1 = state, +2 = control variable.
        let ctrl_base = self.alloc_regs(3);
        self.fc().active_local_count = ctrl_base + 3;
        self.compile_expr_list(&st.init_exprs, ctrl_base, 3)?;
        self.fc().free_reg = ctrl_base + 3;

        // User loop variables at R[ctrlBase + 3 ..].
        for v in &st.vars {
            self.bind_local_slot(v);
        }

        let jmp_to_cond = self.emit_jump(Op::Jmp, 0, st.line);
        let body_start = self.current_pc();

        self.fc().loop_stack.push(LoopPatchContext {
            first_local_reg_at_loop_entry: ctrl_base + 3,
            ..Default::default()
        });

        self.enter_block_scope();
        if let Some(body) = st.loop_body.as_deref() {
            for inner in &body.stmts {
                self.compile_stmt(inner)?;
            }
        }
        self.leave_block_scope(st.line);

        let finished = self.fc().loop_stack.pop().unwrap_or_default();

        let cond_pc = self.current_pc();
        self.patch_jump(jmp_to_cond, cond_pc);
        for cj in finished.continue_jumps {
            self.patch_jump(cj, cond_pc);
        }

        let any_captured = st.vars.iter().any(|v| v.is_captured);
        if any_captured {
            self.emit(Op::CloseUpvals, ctrl_base + 3, 0, 0, st.line);
        }

        let n_vars = st.vars.len() as i32;
        self.emit(Op::TForCall, ctrl_base, 0, n_vars, st.line);
        let tfor_loop = self.emit(Op::TForLoop, ctrl_base, 0, 0, st.line);
        self.patch_jump(tfor_loop, body_start);

        for bj in finished.break_jumps {
            self.patch_jump_to_here(bj);
        }

        self.leave_block_scope(st.line);
        Ok(())
    }

    fn compile_do_block(&mut self, st: &Stmt) -> Result<(), CompileError> {
        if let Some(body) = st.loop_body.as_deref() {
            self.compile_block(body)?;
        }
        Ok(())
    }

    fn compile_break_stmt(&mut self, st: &Stmt) -> Result<(), CompileError> {
        let Some(loop_entry) = self
            .fc_ref()
            .loop_stack
            .last()
            .map(|l| l.first_local_reg_at_loop_entry)
        else {
            return Ok(());
        };
        if self.range_has_captured_locals(loop_entry) {
            self.emit(Op::CloseUpvals, loop_entry, 0, 0, st.line);
        }
        let jmp = self.emit_jump(Op::Jmp, 0, st.line);
        if let Some(ctx) = self.fc().loop_stack.last_mut() {
            ctx.break_jumps.push(jmp);
        }
        Ok(())
    }

    fn compile_continue_stmt(&mut self, st: &Stmt) -> Result<(), CompileError> {
        let Some(loop_entry) = self
            .fc_ref()
            .loop_stack
            .last()
            .map(|l| l.first_local_reg_at_loop_entry)
        else {
            return Ok(());
        };
        if self.range_has_captured_locals(loop_entry) {
            self.emit(Op::CloseUpvals, loop_entry, 0, 0, st.line);
        }
        let jmp = self.emit_jump(Op::Jmp, 0, st.line);
        if let Some(ctx) = self.fc().loop_stack.last_mut() {
            ctx.continue_jumps.push(jmp);
        }
        Ok(())
    }

    fn compile_return_stmt(&mut self, st: &Stmt) -> Result<(), CompileError> {
        if st.return_values.is_empty() {
            self.emit(Op::Return, 0, 1, 0, st.line);
            return Ok(());
        }

        let n_ret = st.return_values.len() as i32;
        let last = st.return_values.last().expect("non-empty");

        let ret_base = self.alloc_regs(n_ret);
        for i in 0..(n_ret - 1) {
            self.compile_expr_to_reg(&st.return_values[i as usize], ret_base + i)?;
        }

        if is_multi_ret_expr(Some(last)) {
            if last.kind == ExprKind::Vararg {
                self.emit(Op::Vararg, ret_base + n_ret - 1, 0, 0, st.line);
            } else {
                self.compile_call_expr(last, ret_base + n_ret - 1, -1, false)?;
            }
            self.emit(Op::Return, ret_base, 0, 0, st.line);
        } else {
            self.compile_expr_to_reg(last, ret_base + n_ret - 1)?;
            self.emit(Op::Return, ret_base, n_ret + 1, 0, st.line);
        }
        Ok(())
    }

    // ========================================================================
    // Expressions
    // ========================================================================

    fn compile_expr_list(
        &mut self,
        exprs: &[Expr],
        base_reg: i32,
        num_wanted: i32,
    ) -> Result<(), CompileError> {
        if exprs.is_empty() {
            if num_wanted > 0 {
                self.emit(Op::LoadNil, base_reg, num_wanted - 1, 0, 1);
            }
            return Ok(());
        }

        let n_exprs = exprs.len() as i32;
        for i in 0..(n_exprs - 1) {
            if i < num_wanted {
                self.compile_expr_to_reg(&exprs[i as usize], base_reg + i)?;
            } else {
                let tmp = self.alloc_reg();
                self.compile_expr_to_reg(&exprs[i as usize], tmp)?;
                self.free_reg_to(tmp);
            }
        }

        let last = exprs.last().expect("non-empty");
        let last_idx = n_exprs - 1;
        let remaining_wanted = num_wanted - last_idx;

        if remaining_wanted <= 0 {
            let tmp = self.alloc_reg();
            self.compile_expr_to_reg(last, tmp)?;
            self.free_reg_to(tmp);
            return Ok(());
        }

        if is_multi_ret_expr(Some(last)) {
            if last.kind == ExprKind::Vararg {
                self.emit(
                    Op::Vararg,
                    base_reg + last_idx,
                    remaining_wanted + 1,
                    0,
                    last.line,
                );
            } else {
                self.compile_call_expr(last, base_reg + last_idx, remaining_wanted, false)?;
            }
        } else {
            self.compile_expr_to_reg(last, base_reg + last_idx)?;
            if remaining_wanted > 1 {
                self.emit(
                    Op::LoadNil,
                    base_reg + last_idx + 1,
                    remaining_wanted - 2,
                    0,
                    last.line,
                );
            }
        }
        Ok(())
    }

    /// Compile an expression into a specific register.
    pub fn compile_expr_to_reg(&mut self, ex: &Expr, dest_reg: i32) -> Result<(), CompileError> {
        match ex.kind {
            ExprKind::Nil => {
                self.emit(Op::LoadNil, dest_reg, 0, 0, ex.line);
            }
            ExprKind::Bool => {
                self.emit(Op::LoadBool, dest_reg, i32::from(ex.bool_val), 0, ex.line);
            }
            ExprKind::Number => {
                let n = ex.num_val;
                let fl = n.floor();
                if fl == n && (-32768.0..=32767.0).contains(&n) && !n.is_sign_negative() {
                    self.emit(Op::LoadInt, dest_reg, n as i32, 0, ex.line);
                } else {
                    let k_idx = self.add_number_constant(n);
                    self.emit(Op::LoadK, dest_reg, k_idx, 0, ex.line);
                }
            }
            ExprKind::String => {
                let k_idx = self.add_string_constant(&ex.str_val);
                self.emit(Op::LoadK, dest_reg, k_idx, 0, ex.line);
            }
            ExprKind::Vararg => {
                self.emit(Op::Vararg, dest_reg, 2, 0, ex.line);
            }
            ExprKind::Ident => match ex.resolved.kind {
                BindingKind::Local => {
                    let src = self
                        .fc_ref()
                        .slot_to_reg
                        .get(&ex.resolved.slot)
                        .copied()
                        .unwrap_or(0);
                    if src != dest_reg {
                        self.emit(Op::Move, dest_reg, src, 0, ex.line);
                    }
                }
                BindingKind::Upvalue => {
                    self.emit(Op::GetUpval, dest_reg, ex.resolved.slot, 0, ex.line);
                }
                _ => {
                    let k_idx = self.add_global_constant(&ex.name);
                    self.emit(Op::GetGlobal, dest_reg, k_idx, 0, ex.line);
                }
            },
            ExprKind::TypeAssertion | ExprKind::Paren => {
                let lhs = self.need(ex.lhs.as_deref(), ex.line)?;
                self.compile_expr_to_reg(lhs, dest_reg)?;
            }
            ExprKind::Unary => {
                let saved = self.fc_ref().free_reg;
                let sub_reg = self.alloc_reg();
                let lhs = self.need(ex.lhs.as_deref(), ex.line)?;
                self.compile_expr_to_reg(lhs, sub_reg)?;
                match ex.un_op {
                    UnOp::Neg => {
                        self.emit(Op::Unm, dest_reg, sub_reg, 0, ex.line);
                    }
                    UnOp::Not => {
                        self.emit(Op::Not, dest_reg, sub_reg, 0, ex.line);
                    }
                    UnOp::Len => {
                        self.emit(Op::Len, dest_reg, sub_reg, 0, ex.line);
                    }
                }
                self.free_reg_to(saved);
            }
            ExprKind::Binary => {
                if ex.bin_op == BinOp::And {
                    let lhs = self.need(ex.lhs.as_deref(), ex.line)?;
                    self.compile_expr_to_reg(lhs, dest_reg)?;
                    let jmp = self.emit(Op::AndTest, dest_reg, dest_reg, 0, ex.line);
                    let rhs = self.need(ex.rhs.as_deref(), ex.line)?;
                    self.compile_expr_to_reg(rhs, dest_reg)?;
                    self.patch_jump_to_here(jmp);
                    return Ok(());
                }
                if ex.bin_op == BinOp::Or {
                    let lhs = self.need(ex.lhs.as_deref(), ex.line)?;
                    self.compile_expr_to_reg(lhs, dest_reg)?;
                    let jmp = self.emit(Op::OrTest, dest_reg, dest_reg, 0, ex.line);
                    let rhs = self.need(ex.rhs.as_deref(), ex.line)?;
                    self.compile_expr_to_reg(rhs, dest_reg)?;
                    self.patch_jump_to_here(jmp);
                    return Ok(());
                }

                if ex.bin_op == BinOp::Concat {
                    // Flatten right-leaning concat chains into contiguous regs.
                    let mut parts: Vec<&Expr> = Vec::new();
                    let mut cur: Option<&Expr> = Some(ex);
                    while let Some(e) = cur {
                        if e.kind == ExprKind::Binary && e.bin_op == BinOp::Concat {
                            if let Some(lhs) = e.lhs.as_deref() {
                                parts.push(lhs);
                            }
                            cur = e.rhs.as_deref();
                        } else {
                            parts.push(e);
                            cur = None;
                        }
                    }

                    let saved = self.fc_ref().free_reg;
                    let count = parts.len() as i32;
                    let base = self.alloc_regs(count);
                    for (i, part) in parts.iter().enumerate() {
                        self.compile_expr_to_reg(part, base + i as i32)?;
                    }
                    self.emit(Op::Concat, dest_reg, base, base + count - 1, ex.line);
                    self.free_reg_to(saved);
                    return Ok(());
                }

                let saved = self.fc_ref().free_reg;
                let l_reg = self.alloc_reg();
                let lhs = self.need(ex.lhs.as_deref(), ex.line)?;
                self.compile_expr_to_reg(lhs, l_reg)?;
                let r_reg = self.alloc_reg();
                let rhs = self.need(ex.rhs.as_deref(), ex.line)?;
                self.compile_expr_to_reg(rhs, r_reg)?;

                match ex.bin_op {
                    BinOp::Add => {
                        self.emit(Op::Add, dest_reg, l_reg, r_reg, ex.line);
                    }
                    BinOp::Sub => {
                        self.emit(Op::Sub, dest_reg, l_reg, r_reg, ex.line);
                    }
                    BinOp::Mul => {
                        self.emit(Op::Mul, dest_reg, l_reg, r_reg, ex.line);
                    }
                    BinOp::Div => {
                        self.emit(Op::Div, dest_reg, l_reg, r_reg, ex.line);
                    }
                    BinOp::IDiv => {
                        self.emit(Op::IDiv, dest_reg, l_reg, r_reg, ex.line);
                    }
                    BinOp::Mod => {
                        self.emit(Op::Mod, dest_reg, l_reg, r_reg, ex.line);
                    }
                    BinOp::Pow => {
                        self.emit(Op::Pow, dest_reg, l_reg, r_reg, ex.line);
                    }
                    BinOp::Eq => {
                        self.emit(Op::Eq, dest_reg, l_reg, r_reg, ex.line);
                    }
                    BinOp::Neq => {
                        self.emit(Op::Neq, dest_reg, l_reg, r_reg, ex.line);
                    }
                    BinOp::Lt => {
                        self.emit(Op::Lt, dest_reg, l_reg, r_reg, ex.line);
                    }
                    BinOp::Le => {
                        self.emit(Op::Le, dest_reg, l_reg, r_reg, ex.line);
                    }
                    BinOp::Gt => {
                        self.emit(Op::Gt, dest_reg, l_reg, r_reg, ex.line);
                    }
                    BinOp::Ge => {
                        self.emit(Op::Ge, dest_reg, l_reg, r_reg, ex.line);
                    }
                    _ => {}
                }
                self.free_reg_to(saved);
            }
            ExprKind::IfExpr => self.compile_if_expr(ex, dest_reg)?,
            ExprKind::InterpString => self.compile_interp_string(ex, dest_reg)?,
            ExprKind::TableCtor => self.compile_table_ctor(ex, dest_reg)?,
            ExprKind::FunctionExpr => {
                let fb = self.need(ex.func_body.as_ref(), ex.line)?;
                let child = self.compile_function_body(fb)?;
                let p_idx = {
                    let proto = self.fc_ref().proto;
                    let p = self.vm.proto_mut(proto).expect("proto slot");
                    let idx = p.protos.len() as i32;
                    p.protos.push(child);
                    idx
                };
                let proto = self.fc_ref().proto;
                self.vm.write_barrier(proto, child);
                self.emit(Op::Closure, dest_reg, p_idx, 0, ex.line);
            }
            ExprKind::Index => {
                let saved = self.fc_ref().free_reg;
                let b_reg = self.alloc_reg();
                let base = self.need(ex.base_expr.as_deref(), ex.line)?;
                self.compile_expr_to_reg(base, b_reg)?;
                let k_reg = self.alloc_reg();
                let key = self.need(ex.index_expr.as_deref(), ex.line)?;
                self.compile_expr_to_reg(key, k_reg)?;
                self.emit(Op::GetTable, dest_reg, b_reg, k_reg, ex.line);
                self.free_reg_to(saved);
            }
            ExprKind::Field => {
                let saved = self.fc_ref().free_reg;
                let b_reg = self.alloc_reg();
                let base = self.need(ex.base_expr.as_deref(), ex.line)?;
                self.compile_expr_to_reg(base, b_reg)?;
                let fk = self.add_string_constant(&ex.member_name);
                self.emit(Op::GetField, dest_reg, b_reg, fk, ex.line);
                self.free_reg_to(saved);
            }
            ExprKind::Call | ExprKind::MethodCall => {
                let saved = self.fc_ref().free_reg;
                let call_base = self.alloc_reg();
                self.compile_call_expr(ex, call_base, 1, false)?;
                if call_base != dest_reg {
                    self.emit(Op::Move, dest_reg, call_base, 0, ex.line);
                }
                self.free_reg_to(saved);
            }
        }
        Ok(())
    }

    fn compile_if_expr(&mut self, ex: &Expr, dest_reg: i32) -> Result<(), CompileError> {
        let mut end_jumps: Vec<i32> = Vec::new();
        let saved = self.fc_ref().free_reg;

        let cond = self.need(ex.cond_expr.as_deref(), ex.line)?;
        let cond_reg = self.alloc_reg();
        self.compile_expr_to_reg(cond, cond_reg)?;
        let false_jmp = self.emit_jump(Op::JmpFalse, cond_reg, ex.line);
        self.free_reg_to(saved);

        let then_expr = self.need(ex.then_expr.as_deref(), ex.line)?;
        self.compile_expr_to_reg(then_expr, dest_reg)?;
        end_jumps.push(self.emit_jump(Op::Jmp, 0, ex.line));
        self.patch_jump_to_here(false_jmp);

        for br in &ex.else_if_exprs {
            let cond = self.need(br.condition.as_deref(), br.line)?;
            let br_cond = self.alloc_reg();
            self.compile_expr_to_reg(cond, br_cond)?;
            let br_false = self.emit_jump(Op::JmpFalse, br_cond, br.line);
            self.free_reg_to(saved);

            let then_expr = self.need(br.then_expr.as_deref(), br.line)?;
            self.compile_expr_to_reg(then_expr, dest_reg)?;
            end_jumps.push(self.emit_jump(Op::Jmp, 0, br.line));
            self.patch_jump_to_here(br_false);
        }

        let else_expr = self.need(ex.else_expr.as_deref(), ex.line)?;
        self.compile_expr_to_reg(else_expr, dest_reg)?;

        for ej in end_jumps {
            self.patch_jump_to_here(ej);
        }
        Ok(())
    }

    fn compile_interp_string(&mut self, ex: &Expr, dest_reg: i32) -> Result<(), CompileError> {
        let saved = self.fc_ref().free_reg;
        let n_expr = ex.interp_exprs.len();
        let total_parts = (n_expr * 2 + 1) as i32;
        let concat_base = self.alloc_regs(total_parts);
        let mut cur_idx = 0i32;

        for i in 0..n_expr {
            let segment = ex
                .interp_segments
                .get(i)
                .map(|s| s.as_slice())
                .unwrap_or(&[]);
            if !segment.is_empty() {
                let sk = self.add_string_constant(segment);
                self.emit(Op::LoadK, concat_base + cur_idx, sk, 0, ex.line);
                cur_idx += 1;
            }
            let target_slot = concat_base + cur_idx;
            let call_base = self.alloc_regs(2);
            let tostr_k = self.add_string_constant(b"tostring");
            self.emit(Op::GetGlobal, call_base, tostr_k, 0, ex.line);
            self.compile_expr_to_reg(&ex.interp_exprs[i], call_base + 1)?;
            self.emit(Op::Call, call_base, 2, 2, ex.line);
            self.emit(Op::Move, target_slot, call_base, 0, ex.line);
            self.free_reg_to(call_base);
            cur_idx += 1;
        }

        if ex.interp_segments.len() > n_expr {
            if let Some(last) = ex.interp_segments.last() {
                if !last.is_empty() {
                    let sk = self.add_string_constant(last);
                    self.emit(Op::LoadK, concat_base + cur_idx, sk, 0, ex.line);
                    cur_idx += 1;
                }
            }
        }

        if cur_idx == 0 {
            let empty_k = self.add_string_constant(b"");
            self.emit(Op::LoadK, dest_reg, empty_k, 0, ex.line);
        } else if cur_idx == 1 {
            if concat_base != dest_reg {
                self.emit(Op::Move, dest_reg, concat_base, 0, ex.line);
            }
        } else {
            self.emit(
                Op::Concat,
                dest_reg,
                concat_base,
                concat_base + cur_idx - 1,
                ex.line,
            );
        }
        self.free_reg_to(saved);
        Ok(())
    }

    fn compile_table_ctor(&mut self, ex: &Expr, dest_reg: i32) -> Result<(), CompileError> {
        let mut n_arr = 0i32;
        let mut n_hash = 0i32;
        for f in &ex.table_fields {
            if f.key.is_none() && f.field_name.is_empty() {
                n_arr += 1;
            } else {
                n_hash += 1;
            }
        }

        let saved = self.fc_ref().free_reg;
        let has_tail_multi = ex.table_fields.last().is_some_and(|f| {
            f.key.is_none() && f.field_name.is_empty() && is_multi_ret_expr(f.value.as_deref())
        });
        let mut work_reg = dest_reg;
        if has_tail_multi && dest_reg < self.fc_ref().free_reg - 1 {
            work_reg = self.alloc_reg();
        } else if work_reg >= self.fc_ref().free_reg {
            self.fc().free_reg = work_reg + 1;
        }

        self.emit(Op::NewTable, work_reg, n_arr, n_hash, ex.line);
        if ex.table_fields.is_empty() {
            self.free_reg_to(saved);
            return Ok(());
        }

        let mut array_one_based = 1i32;
        let n_fields = ex.table_fields.len();

        for (i, f) in ex.table_fields.iter().enumerate() {
            let is_last = i + 1 == n_fields;

            if f.key.is_none() && f.field_name.is_empty() {
                let value = self.need(f.value.as_deref(), f.line)?;
                if is_last && is_multi_ret_expr(Some(value)) {
                    let list_base = self.alloc_reg();
                    if value.kind == ExprKind::Vararg {
                        self.emit(Op::Vararg, list_base, 0, 0, f.line);
                    } else {
                        self.compile_call_expr(value, list_base, -1, false)?;
                    }
                    self.emit(Op::SetList, work_reg, 0, array_one_based, f.line);
                    self.free_reg_to(list_base);
                } else {
                    let val_reg = self.alloc_reg();
                    self.compile_expr_to_reg(value, val_reg)?;
                    self.emit(Op::SetIndexInt, work_reg, array_one_based, val_reg, f.line);
                    self.free_reg_to(val_reg);
                    array_one_based += 1;
                }
            } else if !f.field_name.is_empty() {
                let fk = self.add_string_constant(&f.field_name);
                let val_reg = self.alloc_reg();
                let value = self.need(f.value.as_deref(), f.line)?;
                self.compile_expr_to_reg(value, val_reg)?;
                self.emit(Op::SetField, work_reg, fk, val_reg, f.line);
                self.free_reg_to(val_reg);
            } else {
                let key_reg = self.alloc_reg();
                let key = self.need(f.key.as_deref(), f.line)?;
                self.compile_expr_to_reg(key, key_reg)?;
                let val_reg = self.alloc_reg();
                let value = self.need(f.value.as_deref(), f.line)?;
                self.compile_expr_to_reg(value, val_reg)?;
                self.emit(Op::SetTable, work_reg, key_reg, val_reg, f.line);
                self.free_reg_to(key_reg);
            }
        }

        if work_reg != dest_reg {
            self.emit(Op::Move, dest_reg, work_reg, 0, ex.line);
        }
        self.free_reg_to(saved);
        Ok(())
    }

    fn compile_call_expr(
        &mut self,
        ex: &Expr,
        base_reg: i32,
        num_wanted: i32,
        is_tail_call: bool,
    ) -> Result<(), CompileError> {
        // freeReg must start at least after baseReg.
        if self.fc_ref().free_reg <= base_reg {
            self.fc().free_reg = base_reg + 1;
        }

        let mut arg_start = base_reg + 1;
        let mut implicit_self = 0i32;

        if ex.kind == ExprKind::MethodCall {
            // R[base] = obj[method], R[base+1] = obj.
            let free = self.fc_ref().free_reg;
            if free < base_reg + 2 {
                self.alloc_regs((base_reg + 2) - free);
            }
            let obj_reg = self.alloc_reg();
            let base = self.need(ex.base_expr.as_deref(), ex.line)?;
            self.compile_expr_to_reg(base, obj_reg)?;
            let meth_k = self.add_string_constant(&ex.member_name);
            self.emit(Op::Self_, base_reg, obj_reg, meth_k, ex.line);
            self.free_reg_to(base_reg + 2);
            arg_start = base_reg + 2;
            implicit_self = 1;
        } else {
            let base = self.need(ex.base_expr.as_deref(), ex.line)?;
            self.compile_expr_to_reg(base, base_reg)?;
            self.free_reg_to(base_reg + 1);
        }

        let n_args = ex.call_args.len() as i32;
        let last_is_multi = n_args > 0 && is_multi_ret_expr(ex.call_args.last());
        if n_args > 0 {
            let fixed_args = if last_is_multi { n_args - 1 } else { n_args };
            if fixed_args > 0 {
                self.alloc_regs(fixed_args);
                for i in 0..fixed_args {
                    self.compile_expr_to_reg(&ex.call_args[i as usize], arg_start + i)?;
                    self.free_reg_to(arg_start + i + 1);
                }
            }
            if last_is_multi {
                let last_arg_reg = arg_start + fixed_args;
                let free = self.fc_ref().free_reg;
                if free <= last_arg_reg {
                    self.alloc_regs(last_arg_reg - free + 1);
                }
                let last_arg = ex.call_args.last().expect("checked");
                if last_arg.kind == ExprKind::Vararg {
                    self.emit(Op::Vararg, last_arg_reg, 0, 0, last_arg.line);
                } else {
                    self.compile_call_expr(last_arg, last_arg_reg, -1, false)?;
                }
            }
        }

        let b_operand = if last_is_multi {
            0
        } else {
            1 + implicit_self + n_args
        };
        let c_operand = if num_wanted < 0 { 0 } else { num_wanted + 1 };

        if is_tail_call {
            self.emit(Op::TailCall, base_reg, b_operand, c_operand, ex.line);
        } else {
            self.emit(Op::Call, base_reg, b_operand, c_operand, ex.line);
        }

        if num_wanted > 0 {
            let needed_end = base_reg + num_wanted;
            let proto = self.fc_ref().proto;
            let p = self.vm.proto_mut(proto).expect("proto slot");
            if needed_end > p.max_stack_size {
                p.max_stack_size = needed_end;
            }
        }
        Ok(())
    }

    /// Disassemble a prototype, resolving child prototypes through `resolve`.
    pub fn disassemble<'p>(
        proto: &clvm_core::GCProto,
        recursive: bool,
        resolve: impl Fn(clvm_core::GcRef) -> Option<&'p clvm_core::GCProto>,
    ) -> String {
        clvm_bytecode::disassemble(proto, recursive, resolve)
    }
}

/// True for expressions that can produce multiple values.
fn is_multi_ret_expr(e: Option<&Expr>) -> bool {
    matches!(
        e.map(|e| e.kind),
        Some(ExprKind::Call | ExprKind::MethodCall | ExprKind::Vararg)
    )
}
