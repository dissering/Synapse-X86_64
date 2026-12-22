//! Constant folding, mirroring the `optimizeAstConstants` pass of
//! `CLVM/Compiler/src/clvm_compiler.cpp`.

use clvm_parser::{BinOp, Block, Expr, ExprKind, FuncBody, Stmt, StmtKind, UnOp};

/// Floor division used by Luau's `//`.
fn luau_floor_div(a: f64, b: f64) -> f64 {
    (a / b).floor()
}

/// Luau's `%`, which takes the sign of the divisor.
fn luau_mod(a: f64, b: f64) -> f64 {
    if b == 0.0 {
        return f64::NAN;
    }
    let mut r = a % b;
    if (r > 0.0 && b < 0.0) || (r < 0.0 && b > 0.0) {
        r += b;
    }
    r
}

fn is_const_literal(expr: Option<&Expr>) -> bool {
    matches!(
        expr.map(|e| e.kind),
        Some(ExprKind::Nil | ExprKind::Bool | ExprKind::Number | ExprKind::String)
    )
}

fn const_truthy(expr: Option<&Expr>) -> bool {
    let Some(e) = expr else { return false };
    match e.kind {
        ExprKind::Nil => false,
        ExprKind::Bool => e.bool_val,
        _ => true,
    }
}

/// Fold constants in a whole function body.
pub fn optimize_ast_constants(fn_body: &mut FuncBody) {
    if let Some(body) = fn_body.body.as_mut() {
        fold_block(body);
    }
}

/// Fold constants in a block.
pub fn fold_block(blk: &mut Block) {
    for st in &mut blk.stmts {
        fold_stmt(st);
    }
}

/// Fold constants in a statement.
pub fn fold_stmt(st: &mut Stmt) {
    match st.kind {
        StmtKind::LocalDecl => {
            for e in &mut st.init_exprs {
                fold_expr_ref(e);
            }
        }
        StmtKind::LocalFunc | StmtKind::FuncDecl => {
            if let Some(fb) = st.func_body.as_mut() {
                optimize_ast_constants(fb);
            }
        }
        StmtKind::Assign => {
            for t in &mut st.targets {
                fold_expr_ref(t);
            }
            for v in &mut st.init_exprs {
                fold_expr_ref(v);
            }
        }
        StmtKind::CompoundAssign => {
            fold_expr(&mut st.compound_target);
            fold_expr(&mut st.compound_value);
        }
        StmtKind::ExprStmt => {
            fold_expr(&mut st.call_expr);
        }
        StmtKind::IfStmt => {
            fold_expr(&mut st.condition);
            if let Some(b) = st.then_block.as_mut() {
                fold_block(b);
            }
            for br in &mut st.else_if_branches {
                fold_expr(&mut br.condition);
                if let Some(b) = br.then_block.as_mut() {
                    fold_block(b);
                }
            }
            if let Some(b) = st.else_block.as_mut() {
                fold_block(b);
            }
        }
        StmtKind::WhileStmt | StmtKind::RepeatStmt => {
            fold_expr(&mut st.condition);
            if let Some(b) = st.loop_body.as_mut() {
                fold_block(b);
            }
        }
        StmtKind::NumericFor => {
            fold_expr(&mut st.for_start);
            fold_expr(&mut st.for_limit);
            fold_expr(&mut st.for_step);
            if let Some(b) = st.loop_body.as_mut() {
                fold_block(b);
            }
        }
        StmtKind::GenericFor => {
            for e in &mut st.init_exprs {
                fold_expr_ref(e);
            }
            if let Some(b) = st.loop_body.as_mut() {
                fold_block(b);
            }
        }
        StmtKind::DoBlock => {
            if let Some(b) = st.loop_body.as_mut() {
                fold_block(b);
            }
        }
        StmtKind::ReturnStmt => {
            for r in &mut st.return_values {
                fold_expr_ref(r);
            }
        }
        StmtKind::BreakStmt | StmtKind::ContinueStmt | StmtKind::TypeDecl => {}
    }
}

fn fold_expr_ref(expr: &mut Expr) {
    let mut slot = Some(Box::new(std::mem::take(expr)));
    fold_expr(&mut slot);
    if let Some(folded) = slot {
        *expr = *folded;
    }
}

fn number_expr(line: i32, column: i32, n: f64) -> Box<Expr> {
    let mut e = Expr::new(ExprKind::Number, line, column);
    e.num_val = n;
    Box::new(e)
}

fn bool_expr(line: i32, column: i32, b: bool) -> Box<Expr> {
    let mut e = Expr::new(ExprKind::Bool, line, column);
    e.bool_val = b;
    Box::new(e)
}

/// Fold one expression slot, replacing it when the result is constant.
pub fn fold_expr(slot: &mut Option<Box<Expr>>) {
    let Some(expr) = slot.as_mut() else { return };

    match expr.kind {
        ExprKind::Nil
        | ExprKind::Bool
        | ExprKind::Number
        | ExprKind::String
        | ExprKind::Vararg
        | ExprKind::Ident => {}

        ExprKind::TypeAssertion => {
            fold_expr(&mut expr.lhs);
            if expr.lhs.is_some() {
                *slot = expr.lhs.take();
            }
        }

        ExprKind::Paren => {
            fold_expr(&mut expr.lhs);
            if expr
                .lhs
                .as_deref()
                .is_some_and(|e| is_const_literal(Some(e)))
            {
                *slot = expr.lhs.take();
            }
        }

        ExprKind::Unary => {
            fold_expr(&mut expr.lhs);
            let Some(sub) = expr.lhs.as_deref() else {
                return;
            };
            let line = expr.line;
            let column = expr.column;
            match expr.un_op {
                UnOp::Neg if sub.kind == ExprKind::Number => {
                    *slot = Some(number_expr(line, column, -sub.num_val));
                }
                UnOp::Not if is_const_literal(Some(sub)) => {
                    *slot = Some(bool_expr(line, column, !const_truthy(Some(sub))));
                }
                UnOp::Len if sub.kind == ExprKind::String => {
                    *slot = Some(number_expr(line, column, sub.str_val.len() as f64));
                }
                _ => {}
            }
        }

        ExprKind::Binary => {
            fold_expr(&mut expr.lhs);
            fold_expr(&mut expr.rhs);
            let (Some(l), Some(r)) = (expr.lhs.as_deref(), expr.rhs.as_deref()) else {
                return;
            };
            let line = expr.line;
            let column = expr.column;
            let bin_op = expr.bin_op;

            if bin_op == BinOp::And && is_const_literal(Some(l)) {
                *slot = if !const_truthy(Some(l)) {
                    expr.lhs.take()
                } else {
                    expr.rhs.take()
                };
                return;
            }
            if bin_op == BinOp::Or && is_const_literal(Some(l)) {
                *slot = if const_truthy(Some(l)) {
                    expr.lhs.take()
                } else {
                    expr.rhs.take()
                };
                return;
            }

            if l.kind == ExprKind::Number && r.kind == ExprKind::Number {
                let a = l.num_val;
                let b = r.num_val;
                let folded = match bin_op {
                    BinOp::Add => Some(number_expr(line, column, a + b)),
                    BinOp::Sub => Some(number_expr(line, column, a - b)),
                    BinOp::Mul => Some(number_expr(line, column, a * b)),
                    BinOp::Div => {
                        if b != 0.0 {
                            Some(number_expr(line, column, a / b))
                        } else {
                            None
                        }
                    }
                    BinOp::IDiv => {
                        if b != 0.0 {
                            Some(number_expr(line, column, luau_floor_div(a, b)))
                        } else {
                            None
                        }
                    }
                    BinOp::Mod => {
                        if b != 0.0 {
                            Some(number_expr(line, column, luau_mod(a, b)))
                        } else {
                            None
                        }
                    }
                    BinOp::Pow => Some(number_expr(line, column, a.powf(b))),
                    BinOp::Eq => Some(bool_expr(line, column, a == b)),
                    BinOp::Neq => Some(bool_expr(line, column, a != b)),
                    BinOp::Lt => Some(bool_expr(line, column, a < b)),
                    BinOp::Le => Some(bool_expr(line, column, a <= b)),
                    BinOp::Gt => Some(bool_expr(line, column, a > b)),
                    BinOp::Ge => Some(bool_expr(line, column, a >= b)),
                    _ => None,
                };
                if let Some(folded) = folded {
                    *slot = Some(folded);
                }
                return;
            }

            if bin_op == BinOp::Concat && l.kind == ExprKind::String && r.kind == ExprKind::String {
                let mut bytes = l.str_val.clone();
                bytes.extend_from_slice(&r.str_val);
                let mut folded = Expr::new(ExprKind::String, line, column);
                folded.str_val = bytes;
                *slot = Some(Box::new(folded));
            }
        }

        ExprKind::IfExpr => {
            fold_expr(&mut expr.cond_expr);
            fold_expr(&mut expr.then_expr);
            for br in &mut expr.else_if_exprs {
                fold_expr(&mut br.condition);
                fold_expr(&mut br.then_expr);
            }
            fold_expr(&mut expr.else_expr);
            if expr.else_if_exprs.is_empty() && is_const_literal(expr.cond_expr.as_deref()) {
                *slot = if const_truthy(expr.cond_expr.as_deref()) {
                    expr.then_expr.take()
                } else {
                    expr.else_expr.take()
                };
            }
        }

        ExprKind::InterpString => {
            for sub in &mut expr.interp_exprs {
                fold_expr_ref(sub);
            }
        }

        ExprKind::TableCtor => {
            for f in &mut expr.table_fields {
                fold_expr(&mut f.key);
                fold_expr(&mut f.value);
            }
        }

        ExprKind::FunctionExpr => {
            if let Some(fb) = expr.func_body.as_mut() {
                optimize_ast_constants(fb);
            }
        }

        ExprKind::Index => {
            fold_expr(&mut expr.base_expr);
            fold_expr(&mut expr.index_expr);
        }

        ExprKind::Field => {
            fold_expr(&mut expr.base_expr);
        }

        ExprKind::Call | ExprKind::MethodCall => {
            fold_expr(&mut expr.base_expr);
            for arg in &mut expr.call_args {
                fold_expr_ref(arg);
            }
        }
    }
}
