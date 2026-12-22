//! Scope resolver and upvalue analysis, mirroring `ScopeResolver` from
//! `CLVM/Bytecode/src/resolver.cpp`.

use std::collections::HashMap;

use clvm_core::CompileError;
use clvm_parser::{
    BindingKind, Block, Expr, ExprKind, FuncBody, LocalVarDecl, ResolvedVar, Stmt, StmtKind,
    UpvalDesc,
};

/// One active local during resolution, mirroring `clvm::ResolverLocal`.
#[derive(Clone, Debug)]
struct ResolverLocal {
    name: Vec<u8>,
    slot: i32,
    scope_depth: i32,
    is_captured: bool,
    is_const: bool,
    /// Sequence number of the declaration inside its function.
    decl_seq: usize,
}

/// Per-function resolver state, mirroring `clvm::ResolverFuncState`.
#[derive(Debug)]
struct ResolverFuncState {
    parent: Option<usize>,
    scope_depth: i32,
    max_slots: i32,
    active_locals: Vec<ResolverLocal>,
    upvals: Vec<UpvalDesc>,
    local_map: HashMap<Vec<u8>, Vec<i32>>,
    is_vararg: bool,
    ordinal: usize,
    decl_count: usize,
}

/// Captured-declaration flags: `captured[function ordinal][decl sequence]`.
type CapturedFlags = Vec<Vec<bool>>;

/// Scope resolver, mirroring `clvm::ScopeResolver`.
pub struct ScopeResolver {
    chunk: String,
    states: Vec<ResolverFuncState>,
    next_ordinal: usize,
    captured: CapturedFlags,
}

impl ScopeResolver {
    /// Build a resolver reporting errors against `chunk_name`.
    pub fn new(chunk_name: &str) -> Self {
        Self {
            chunk: chunk_name.to_string(),
            states: Vec::new(),
            next_ordinal: 0,
            captured: Vec::new(),
        }
    }

    /// Name without the one-byte chunk prefix, like the C++ constructor.
    pub fn chunk_name(&self) -> &str {
        &self.chunk
    }

    fn error(&self, line: i32, message: &str) -> CompileError {
        CompileError::new(self.chunk.clone(), line, message)
    }

    fn begin_scope(&mut self) {
        if let Some(fs) = self.states.last_mut() {
            fs.scope_depth += 1;
        }
    }

    fn end_scope(&mut self) {
        let Some(fs) = self.states.last_mut() else {
            return;
        };
        let ordinal = fs.ordinal;
        while fs
            .active_locals
            .last()
            .is_some_and(|loc| loc.scope_depth == fs.scope_depth)
        {
            let loc = fs.active_locals.pop().expect("checked above");
            if loc.is_captured {
                if self.captured.len() <= ordinal {
                    self.captured.resize(ordinal + 1, Vec::new());
                }
                let flags = &mut self.captured[ordinal];
                if flags.len() <= loc.decl_seq {
                    flags.resize(loc.decl_seq + 1, false);
                }
                flags[loc.decl_seq] = true;
            }
            if let Some(slots) = fs.local_map.get_mut(&loc.name) {
                slots.pop();
                if slots.is_empty() {
                    fs.local_map.remove(&loc.name);
                }
            }
        }
        fs.scope_depth -= 1;
    }

    fn declare_local(&mut self, decl: &mut LocalVarDecl) -> i32 {
        let Some(fs) = self.states.last_mut() else {
            return -1;
        };
        let slot = fs.active_locals.len() as i32;
        decl.resolved_slot = slot;
        let decl_seq = fs.decl_count;
        fs.decl_count += 1;
        fs.local_map
            .entry(decl.name.clone())
            .or_default()
            .push(slot);
        fs.active_locals.push(ResolverLocal {
            name: decl.name.clone(),
            slot,
            scope_depth: fs.scope_depth,
            is_captured: false,
            is_const: decl.is_const,
            decl_seq,
        });
        if slot + 1 > fs.max_slots {
            fs.max_slots = slot + 1;
        }
        slot
    }

    fn resolve_local_in_func(fs: &ResolverFuncState, name: &[u8]) -> i32 {
        fs.local_map
            .get(name)
            .and_then(|v| v.last())
            .copied()
            .unwrap_or(-1)
    }

    fn binding_is_const(states: &[ResolverFuncState], idx: Option<usize>, name: &[u8]) -> bool {
        let Some(idx) = idx else { return false };
        let fs = &states[idx];
        for loc in fs.active_locals.iter().rev() {
            if loc.name == name {
                return loc.is_const;
            }
        }
        Self::binding_is_const(states, fs.parent, name)
    }

    fn add_upvalue(fs: &mut ResolverFuncState, name: &[u8], in_stack: bool, index: i32) -> i32 {
        for (i, uv) in fs.upvals.iter().enumerate() {
            if uv.in_stack == in_stack && uv.index == index {
                return i as i32;
            }
        }
        fs.upvals.push(UpvalDesc {
            name: name.to_vec(),
            in_stack,
            index,
        });
        (fs.upvals.len() - 1) as i32
    }

    fn resolve_upvalue_in_func(&mut self, fs_idx: usize, name: &[u8]) -> i32 {
        let Some(parent_idx) = self.states[fs_idx].parent else {
            return -1;
        };

        let parent_local = Self::resolve_local_in_func(&self.states[parent_idx], name);
        if parent_local >= 0 {
            let slot = {
                let parent = &mut self.states[parent_idx];
                let loc = &mut parent.active_locals[parent_local as usize];
                loc.is_captured = true;
                loc.slot
            };
            let child = &mut self.states[fs_idx];
            return Self::add_upvalue(child, name, true, slot);
        }

        let parent_upval = self.resolve_upvalue_in_func(parent_idx, name);
        if parent_upval >= 0 {
            let child = &mut self.states[fs_idx];
            return Self::add_upvalue(child, name, false, parent_upval);
        }

        -1
    }

    fn resolve_identifier(&mut self, name: &[u8]) -> ResolvedVar {
        let mut rv = ResolvedVar::default();
        let Some(cur_idx) = self.states.len().checked_sub(1) else {
            rv.kind = BindingKind::Global;
            return rv;
        };

        let local_idx = Self::resolve_local_in_func(&self.states[cur_idx], name);
        if local_idx >= 0 {
            let loc = &self.states[cur_idx].active_locals[local_idx as usize];
            rv.kind = BindingKind::Local;
            rv.slot = loc.slot;
            rv.scope_depth = loc.scope_depth;
            rv.is_captured = loc.is_captured;
            return rv;
        }

        let up_idx = self.resolve_upvalue_in_func(cur_idx, name);
        if up_idx >= 0 {
            rv.kind = BindingKind::Upvalue;
            rv.slot = up_idx;
            rv.is_captured = true;
            return rv;
        }

        rv.kind = BindingKind::Global;
        rv.slot = -1;
        rv
    }

    /// Resolve a whole chunk and write capture flags back into its declarations.
    pub fn resolve_chunk(&mut self, root: &mut FuncBody) -> Result<(), CompileError> {
        self.resolve_func_body(root)?;
        let flags = std::mem::take(&mut self.captured);
        let mut ordinal = 0usize;
        apply_captured(root, &flags, &mut ordinal);
        Ok(())
    }

    fn resolve_func_body(&mut self, fn_body: &mut FuncBody) -> Result<(), CompileError> {
        let ordinal = self.next_ordinal;
        self.next_ordinal += 1;
        let parent = self.states.len().checked_sub(1);
        self.states.push(ResolverFuncState {
            parent,
            scope_depth: 0,
            max_slots: 0,
            active_locals: Vec::new(),
            upvals: Vec::new(),
            local_map: HashMap::new(),
            is_vararg: fn_body.is_vararg,
            ordinal,
            decl_count: 0,
        });

        self.begin_scope();
        for param in &mut fn_body.params {
            self.declare_local(param);
        }

        if let Some(body) = fn_body.body.as_mut() {
            for st in &mut body.stmts {
                self.resolve_stmt(st)?;
            }
        }

        self.end_scope();

        let state = self.states.pop().expect("pushed above");
        fn_body.resolved_upvals = state.upvals;
        fn_body.max_local_slots = state.max_slots;
        Ok(())
    }

    fn resolve_block(&mut self, blk: &mut Block) -> Result<(), CompileError> {
        self.begin_scope();
        for st in &mut blk.stmts {
            self.resolve_stmt(st)?;
        }
        self.end_scope();
        Ok(())
    }

    fn resolve_stmt(&mut self, st: &mut Stmt) -> Result<(), CompileError> {
        match st.kind {
            StmtKind::LocalDecl => {
                // Initializers are evaluated before the new locals enter scope.
                for init in &mut st.init_exprs {
                    self.resolve_expr(init)?;
                }
                for v in &mut st.vars {
                    self.declare_local(v);
                }
            }
            StmtKind::LocalFunc => {
                self.declare_local(&mut st.local_func_var);
                if let Some(fb) = st.func_body.as_mut() {
                    self.resolve_func_body(fb)?;
                }
            }
            StmtKind::FuncDecl => {
                if let Some(root) = st.func_name_path.first() {
                    st.func_root_resolved = self.resolve_identifier(root);
                }
                if let Some(fb) = st.func_body.as_mut() {
                    self.resolve_func_body(fb)?;
                }
            }
            StmtKind::Assign => {
                let is_const = {
                    let cur = self.states.len().checked_sub(1);
                    st.targets.iter().any(|t| {
                        t.kind == ExprKind::Ident
                            && Self::binding_is_const(&self.states, cur, &t.name)
                    })
                };
                if is_const {
                    return Err(
                        self.error(st.line, "Assigned expression must be a variable or a field")
                    );
                }
                for t in &mut st.targets {
                    self.resolve_expr(t)?;
                }
                for val in &mut st.init_exprs {
                    self.resolve_expr(val)?;
                }
            }
            StmtKind::CompoundAssign => {
                let is_const = {
                    let cur = self.states.len().checked_sub(1);
                    st.compound_target.as_ref().is_some_and(|t| {
                        t.kind == ExprKind::Ident
                            && Self::binding_is_const(&self.states, cur, &t.name)
                    })
                };
                if is_const {
                    return Err(
                        self.error(st.line, "Assigned expression must be a variable or a field")
                    );
                }
                if let Some(t) = st.compound_target.as_mut() {
                    self.resolve_expr(t)?;
                }
                if let Some(v) = st.compound_value.as_mut() {
                    self.resolve_expr(v)?;
                }
            }
            StmtKind::ExprStmt => {
                if let Some(e) = st.call_expr.as_mut() {
                    self.resolve_expr(e)?;
                }
            }
            StmtKind::IfStmt => {
                if let Some(c) = st.condition.as_mut() {
                    self.resolve_expr(c)?;
                }
                if let Some(b) = st.then_block.as_mut() {
                    self.resolve_block(b)?;
                }
                for br in &mut st.else_if_branches {
                    if let Some(c) = br.condition.as_mut() {
                        self.resolve_expr(c)?;
                    }
                    if let Some(b) = br.then_block.as_mut() {
                        self.resolve_block(b)?;
                    }
                }
                if let Some(b) = st.else_block.as_mut() {
                    self.resolve_block(b)?;
                }
            }
            StmtKind::WhileStmt => {
                if let Some(c) = st.condition.as_mut() {
                    self.resolve_expr(c)?;
                }
                if let Some(b) = st.loop_body.as_mut() {
                    self.resolve_block(b)?;
                }
            }
            StmtKind::RepeatStmt => {
                // Locals declared in the body are visible to the condition.
                self.begin_scope();
                if let Some(body) = st.loop_body.as_mut() {
                    for inner in &mut body.stmts {
                        self.resolve_stmt(inner)?;
                    }
                }
                if let Some(c) = st.condition.as_mut() {
                    self.resolve_expr(c)?;
                }
                self.end_scope();
            }
            StmtKind::NumericFor => {
                if let Some(e) = st.for_start.as_mut() {
                    self.resolve_expr(e)?;
                }
                if let Some(e) = st.for_limit.as_mut() {
                    self.resolve_expr(e)?;
                }
                if let Some(e) = st.for_step.as_mut() {
                    self.resolve_expr(e)?;
                }
                self.begin_scope();
                self.declare_local(&mut st.num_for_var);
                if let Some(body) = st.loop_body.as_mut() {
                    for inner in &mut body.stmts {
                        self.resolve_stmt(inner)?;
                    }
                }
                self.end_scope();
            }
            StmtKind::GenericFor => {
                for e in &mut st.init_exprs {
                    self.resolve_expr(e)?;
                }
                self.begin_scope();
                for v in &mut st.vars {
                    self.declare_local(v);
                }
                if let Some(body) = st.loop_body.as_mut() {
                    for inner in &mut body.stmts {
                        self.resolve_stmt(inner)?;
                    }
                }
                self.end_scope();
            }
            StmtKind::DoBlock => {
                if let Some(b) = st.loop_body.as_mut() {
                    self.resolve_block(b)?;
                }
            }
            StmtKind::BreakStmt | StmtKind::ContinueStmt | StmtKind::TypeDecl => {}
            StmtKind::ReturnStmt => {
                for rv in &mut st.return_values {
                    self.resolve_expr(rv)?;
                }
            }
        }
        Ok(())
    }

    fn resolve_expr(&mut self, ex: &mut Expr) -> Result<(), CompileError> {
        match ex.kind {
            ExprKind::Nil | ExprKind::Bool | ExprKind::Number | ExprKind::String => {}
            ExprKind::Vararg => {
                let in_vararg = self.states.last().is_some_and(|fs| fs.is_vararg);
                if !in_vararg {
                    return Err(self.error(ex.line, "cannot use '...' outside a vararg function"));
                }
            }
            ExprKind::Ident => {
                ex.resolved = self.resolve_identifier(&ex.name);
            }
            ExprKind::Unary | ExprKind::TypeAssertion | ExprKind::Paren => {
                if let Some(lhs) = ex.lhs.as_mut() {
                    self.resolve_expr(lhs)?;
                }
            }
            ExprKind::Binary => {
                if let Some(lhs) = ex.lhs.as_mut() {
                    self.resolve_expr(lhs)?;
                }
                if let Some(rhs) = ex.rhs.as_mut() {
                    self.resolve_expr(rhs)?;
                }
            }
            ExprKind::IfExpr => {
                if let Some(e) = ex.cond_expr.as_mut() {
                    self.resolve_expr(e)?;
                }
                if let Some(e) = ex.then_expr.as_mut() {
                    self.resolve_expr(e)?;
                }
                for br in &mut ex.else_if_exprs {
                    if let Some(e) = br.condition.as_mut() {
                        self.resolve_expr(e)?;
                    }
                    if let Some(e) = br.then_expr.as_mut() {
                        self.resolve_expr(e)?;
                    }
                }
                if let Some(e) = ex.else_expr.as_mut() {
                    self.resolve_expr(e)?;
                }
            }
            ExprKind::InterpString => {
                for sub in &mut ex.interp_exprs {
                    self.resolve_expr(sub)?;
                }
            }
            ExprKind::TableCtor => {
                for field in &mut ex.table_fields {
                    if let Some(k) = field.key.as_mut() {
                        self.resolve_expr(k)?;
                    }
                    if let Some(v) = field.value.as_mut() {
                        self.resolve_expr(v)?;
                    }
                }
            }
            ExprKind::FunctionExpr => {
                if let Some(fb) = ex.func_body.as_mut() {
                    self.resolve_func_body(fb)?;
                }
            }
            ExprKind::Index => {
                if let Some(e) = ex.base_expr.as_mut() {
                    self.resolve_expr(e)?;
                }
                if let Some(e) = ex.index_expr.as_mut() {
                    self.resolve_expr(e)?;
                }
            }
            ExprKind::Field => {
                if let Some(e) = ex.base_expr.as_mut() {
                    self.resolve_expr(e)?;
                }
            }
            ExprKind::Call | ExprKind::MethodCall => {
                if let Some(e) = ex.base_expr.as_mut() {
                    self.resolve_expr(e)?;
                }
                for arg in &mut ex.call_args {
                    self.resolve_expr(arg)?;
                }
            }
        }
        Ok(())
    }
}

// ============================================================================
// Deferred capture flags
// ============================================================================
//
// The C++ resolver writes `isCaptured` through a pointer to the AST declaration.
// A safe Rust resolver cannot hold such a pointer while the AST is borrowed for
// traversal, so captures are recorded per (function, declaration sequence) and
// applied afterwards by walking the AST in the same declaration order.

fn apply_captured(fn_body: &mut FuncBody, flags: &[Vec<bool>], ordinal: &mut usize) {
    let my = *ordinal;
    *ordinal += 1;
    let mut seq = 0usize;
    let apply = |decl: &mut LocalVarDecl, seq: &mut usize| {
        if let Some(flags) = flags.get(my) {
            if let Some(&captured) = flags.get(*seq) {
                decl.is_captured = captured;
            }
        }
        *seq += 1;
    };
    for param in &mut fn_body.params {
        apply(param, &mut seq);
    }
    if let Some(body) = fn_body.body.as_mut() {
        apply_block(body, flags, ordinal, &mut seq, my);
    }
}

fn apply_block(
    blk: &mut Block,
    flags: &[Vec<bool>],
    ordinal: &mut usize,
    seq: &mut usize,
    my: usize,
) {
    for st in &mut blk.stmts {
        apply_stmt(st, flags, ordinal, seq, my);
    }
}

fn apply_expr(ex: &mut Expr, flags: &[Vec<bool>], ordinal: &mut usize) {
    match ex.kind {
        ExprKind::Nil
        | ExprKind::Bool
        | ExprKind::Number
        | ExprKind::String
        | ExprKind::Ident
        | ExprKind::Vararg => {}
        ExprKind::Unary | ExprKind::TypeAssertion | ExprKind::Paren => {
            if let Some(lhs) = ex.lhs.as_mut() {
                apply_expr(lhs, flags, ordinal);
            }
        }
        ExprKind::Binary => {
            if let Some(lhs) = ex.lhs.as_mut() {
                apply_expr(lhs, flags, ordinal);
            }
            if let Some(rhs) = ex.rhs.as_mut() {
                apply_expr(rhs, flags, ordinal);
            }
        }
        ExprKind::IfExpr => {
            if let Some(e) = ex.cond_expr.as_mut() {
                apply_expr(e, flags, ordinal);
            }
            if let Some(e) = ex.then_expr.as_mut() {
                apply_expr(e, flags, ordinal);
            }
            for br in &mut ex.else_if_exprs {
                if let Some(e) = br.condition.as_mut() {
                    apply_expr(e, flags, ordinal);
                }
                if let Some(e) = br.then_expr.as_mut() {
                    apply_expr(e, flags, ordinal);
                }
            }
            if let Some(e) = ex.else_expr.as_mut() {
                apply_expr(e, flags, ordinal);
            }
        }
        ExprKind::InterpString => {
            for sub in &mut ex.interp_exprs {
                apply_expr(sub, flags, ordinal);
            }
        }
        ExprKind::TableCtor => {
            for field in &mut ex.table_fields {
                if let Some(k) = field.key.as_mut() {
                    apply_expr(k, flags, ordinal);
                }
                if let Some(v) = field.value.as_mut() {
                    apply_expr(v, flags, ordinal);
                }
            }
        }
        ExprKind::FunctionExpr => {
            if let Some(fb) = ex.func_body.as_mut() {
                apply_captured(fb, flags, ordinal);
            }
        }
        ExprKind::Index => {
            if let Some(e) = ex.base_expr.as_mut() {
                apply_expr(e, flags, ordinal);
            }
            if let Some(e) = ex.index_expr.as_mut() {
                apply_expr(e, flags, ordinal);
            }
        }
        ExprKind::Field => {
            if let Some(e) = ex.base_expr.as_mut() {
                apply_expr(e, flags, ordinal);
            }
        }
        ExprKind::Call | ExprKind::MethodCall => {
            if let Some(e) = ex.base_expr.as_mut() {
                apply_expr(e, flags, ordinal);
            }
            for arg in &mut ex.call_args {
                apply_expr(arg, flags, ordinal);
            }
        }
    }
}

fn apply_stmt(st: &mut Stmt, flags: &[Vec<bool>], ordinal: &mut usize, seq: &mut usize, my: usize) {
    let apply = |decl: &mut LocalVarDecl, seq: &mut usize| {
        if let Some(f) = flags.get(my) {
            if let Some(&captured) = f.get(*seq) {
                decl.is_captured = captured;
            }
        }
        *seq += 1;
    };
    match st.kind {
        StmtKind::LocalDecl => {
            for e in &mut st.init_exprs {
                apply_expr(e, flags, ordinal);
            }
            for v in &mut st.vars {
                apply(v, seq);
            }
        }
        StmtKind::LocalFunc => {
            apply(&mut st.local_func_var, seq);
            if let Some(fb) = st.func_body.as_mut() {
                apply_captured(fb, flags, ordinal);
            }
        }
        StmtKind::FuncDecl => {
            if let Some(fb) = st.func_body.as_mut() {
                apply_captured(fb, flags, ordinal);
            }
        }
        StmtKind::Assign => {
            for t in &mut st.targets {
                apply_expr(t, flags, ordinal);
            }
            for v in &mut st.init_exprs {
                apply_expr(v, flags, ordinal);
            }
        }
        StmtKind::CompoundAssign => {
            if let Some(t) = st.compound_target.as_mut() {
                apply_expr(t, flags, ordinal);
            }
            if let Some(v) = st.compound_value.as_mut() {
                apply_expr(v, flags, ordinal);
            }
        }
        StmtKind::ExprStmt => {
            if let Some(e) = st.call_expr.as_mut() {
                apply_expr(e, flags, ordinal);
            }
        }
        StmtKind::IfStmt => {
            if let Some(c) = st.condition.as_mut() {
                apply_expr(c, flags, ordinal);
            }
            if let Some(b) = st.then_block.as_mut() {
                apply_block(b, flags, ordinal, seq, my);
            }
            for br in &mut st.else_if_branches {
                if let Some(c) = br.condition.as_mut() {
                    apply_expr(c, flags, ordinal);
                }
                if let Some(b) = br.then_block.as_mut() {
                    apply_block(b, flags, ordinal, seq, my);
                }
            }
            if let Some(b) = st.else_block.as_mut() {
                apply_block(b, flags, ordinal, seq, my);
            }
        }
        StmtKind::WhileStmt => {
            if let Some(c) = st.condition.as_mut() {
                apply_expr(c, flags, ordinal);
            }
            if let Some(b) = st.loop_body.as_mut() {
                apply_block(b, flags, ordinal, seq, my);
            }
        }
        StmtKind::RepeatStmt => {
            if let Some(b) = st.loop_body.as_mut() {
                for inner in &mut b.stmts {
                    apply_stmt(inner, flags, ordinal, seq, my);
                }
            }
            if let Some(c) = st.condition.as_mut() {
                apply_expr(c, flags, ordinal);
            }
        }
        StmtKind::NumericFor => {
            for e in [&mut st.for_start, &mut st.for_limit, &mut st.for_step] {
                if let Some(e) = e.as_mut() {
                    apply_expr(e, flags, ordinal);
                }
            }
            apply(&mut st.num_for_var, seq);
            if let Some(b) = st.loop_body.as_mut() {
                for inner in &mut b.stmts {
                    apply_stmt(inner, flags, ordinal, seq, my);
                }
            }
        }
        StmtKind::GenericFor => {
            for e in &mut st.init_exprs {
                apply_expr(e, flags, ordinal);
            }
            for v in &mut st.vars {
                apply(v, seq);
            }
            if let Some(b) = st.loop_body.as_mut() {
                for inner in &mut b.stmts {
                    apply_stmt(inner, flags, ordinal, seq, my);
                }
            }
        }
        StmtKind::DoBlock => {
            if let Some(b) = st.loop_body.as_mut() {
                apply_block(b, flags, ordinal, seq, my);
            }
        }
        StmtKind::ReturnStmt => {
            for rv in &mut st.return_values {
                apply_expr(rv, flags, ordinal);
            }
        }
        StmtKind::BreakStmt | StmtKind::ContinueStmt | StmtKind::TypeDecl => {}
    }
}
