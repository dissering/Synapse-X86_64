//! Rust port of CLVM's Luau parser.
//!
//! This crate mirrors `CLVM/Ast/include/ast.hpp` and
//! `CLVM/Ast/src/clvm_parser.cpp` on top of the `clvm-lexer` port: the same AST
//! node types, the same grammar and the same error messages. The C++ parser
//! throws `clvm::CompileException`; this port returns [`CompileError`] values
//! instead, so malformed input never panics.
//!
//! Recursion over external source is bounded by [`MAX_SYNTAX_DEPTH`]: input
//! nested deeper than that fails with a compile error instead of exhausting
//! the stack.
//!
//! C++ `std::string` is a byte string, so every string-valued AST field is a
//! `Vec<u8>`, exactly like the lexer's `Token::lexeme`. The diagnostic AST
//! printer renders such bytes as UTF-8 when they are valid and as Latin-1
//! scalars otherwise.

#![forbid(unsafe_code)]

use std::borrow::Cow;

use clvm_lexer::token_kind_name;
pub use clvm_lexer::{CompileError, Lexer, TokKind, Token};

/// Maximum nesting depth of the recursive descent parser.
///
/// The C++ parser has no limit and relies on the process stack; this port
/// fails closed instead. The limit is deliberately conservative: in an
/// unoptimized build one syntax level costs several large stack frames, so 32
/// keeps the worst case well inside the 2 MiB stack of a default Rust thread.
/// Optimized builds use far less, and 32 levels is still far above anything
/// the conformance suite uses.
pub const MAX_SYNTAX_DEPTH: usize = 32;

// ============================================================================
// Resolved Variable Binding (populated by ScopeResolver in Module 3)
// ============================================================================

/// Same as the C++ `clvm::BindingKind`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum BindingKind {
    #[default]
    Unresolved = 0,
    Local,
    Upvalue,
    Global,
}

/// Same as the C++ `clvm::ResolvedVar`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResolvedVar {
    pub kind: BindingKind,
    /// Local index in the function scope, or upvalue index.
    pub slot: i32,
    pub scope_depth: i32,
    pub is_captured: bool,
}

impl Default for ResolvedVar {
    fn default() -> Self {
        Self {
            kind: BindingKind::Unresolved,
            slot: -1,
            scope_depth: 0,
            is_captured: false,
        }
    }
}

/// Same as the C++ `clvm::UpvalDesc` (`CLVM/Common/include/clvm.hpp`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpvalDesc {
    pub name: Vec<u8>,
    pub in_stack: bool,
    pub index: i32,
}

impl Default for UpvalDesc {
    fn default() -> Self {
        Self {
            name: Vec::new(),
            // The C++ struct initializes `inStack` to true.
            in_stack: true,
            index: 0,
        }
    }
}

// ============================================================================
// Expressions
// ============================================================================

/// Same as the C++ `clvm::ExprKind`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum ExprKind {
    #[default]
    Nil = 0,
    Bool,
    Number,
    String,
    Vararg,
    Ident,
    Unary,
    Binary,
    IfExpr,
    InterpString,
    TableCtor,
    FunctionExpr,
    Index,
    Field,
    Call,
    MethodCall,
    TypeAssertion,
    Paren,
}

/// Same as the C++ `clvm::UnOp`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum UnOp {
    #[default]
    Neg = 0,
    Not,
    Len,
}

/// Same as the C++ `clvm::BinOp`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum BinOp {
    #[default]
    Add = 0,
    Sub,
    Mul,
    Div,
    IDiv,
    Mod,
    Pow,
    Concat,
    Eq,
    Neq,
    Lt,
    Le,
    Gt,
    Ge,
    And,
    Or,
}

/// Same as the C++ `clvm::TableField`.
#[derive(Clone, Debug, PartialEq)]
pub struct TableField {
    /// If `key` is `None` and `field_name` is empty this is an array element.
    /// If `field_name` is not empty this is a record field `{ name = val }`.
    /// If `key` is `Some` this is a general field `{ [key] = val }`.
    pub key: Option<Box<Expr>>,
    pub field_name: Vec<u8>,
    pub value: Option<Box<Expr>>,
    pub line: i32,
}

impl Default for TableField {
    fn default() -> Self {
        Self {
            key: None,
            field_name: Vec::new(),
            value: None,
            line: 1,
        }
    }
}

/// Same as the C++ `clvm::ElseIfBranchExpr`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ElseIfBranchExpr {
    pub condition: Option<Box<Expr>>,
    pub then_expr: Option<Box<Expr>>,
    pub line: i32,
}

/// Same as the C++ `clvm::Expr`.
///
/// The C++ node is a tagged struct with a union-like set of optional members;
/// this port keeps the same shape with `Option<Box<...>>` for the nullable
/// `unique_ptr` members and `Vec<...>` for the pointer vectors.
#[derive(Clone, Debug, PartialEq)]
pub struct Expr {
    pub kind: ExprKind,
    pub line: i32,
    pub column: i32,

    // Literal data
    pub bool_val: bool,
    pub num_val: f64,
    pub str_val: Vec<u8>,

    // Ident & resolved info
    pub name: Vec<u8>,
    pub resolved: ResolvedVar,

    // Unary / Binary
    pub un_op: UnOp,
    pub bin_op: BinOp,
    pub lhs: Option<Box<Expr>>,
    pub rhs: Option<Box<Expr>>,

    // If-Then-Else expression
    pub cond_expr: Option<Box<Expr>>,
    pub then_expr: Option<Box<Expr>>,
    pub else_if_exprs: Vec<ElseIfBranchExpr>,
    pub else_expr: Option<Box<Expr>>,

    // String interpolation: interp_segments.len() == interp_exprs.len() + 1
    pub interp_segments: Vec<Vec<u8>>,
    pub interp_exprs: Vec<Expr>,

    // Table constructor
    pub table_fields: Vec<TableField>,

    // Anonymous function
    pub func_body: Option<Box<FuncBody>>,
    pub attributes: Vec<Vec<u8>>,

    // Index / Field / Call / MethodCall
    pub base_expr: Option<Box<Expr>>,
    pub index_expr: Option<Box<Expr>>,
    pub member_name: Vec<u8>,
    pub call_args: Vec<Expr>,
}

impl Default for Expr {
    fn default() -> Self {
        Self {
            kind: ExprKind::Nil,
            line: 1,
            column: 1,
            bool_val: false,
            num_val: 0.0,
            str_val: Vec::new(),
            name: Vec::new(),
            resolved: ResolvedVar::default(),
            un_op: UnOp::Neg,
            bin_op: BinOp::Add,
            lhs: None,
            rhs: None,
            cond_expr: None,
            then_expr: None,
            else_if_exprs: Vec::new(),
            else_expr: None,
            interp_segments: Vec::new(),
            interp_exprs: Vec::new(),
            table_fields: Vec::new(),
            func_body: None,
            attributes: Vec::new(),
            base_expr: None,
            index_expr: None,
            member_name: Vec::new(),
            call_args: Vec::new(),
        }
    }
}

impl Expr {
    /// Same as the C++ `Expr(ExprKind k, int ln = 1, int col = 1)`.
    pub fn new(kind: ExprKind, line: i32, column: i32) -> Self {
        Self {
            kind,
            line,
            column,
            ..Self::default()
        }
    }
}

// ============================================================================
// Statements
// ============================================================================

/// Same as the C++ `clvm::StmtKind`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum StmtKind {
    LocalDecl = 0,
    LocalFunc,
    FuncDecl,
    Assign,
    CompoundAssign,
    ExprStmt,
    IfStmt,
    WhileStmt,
    RepeatStmt,
    NumericFor,
    GenericFor,
    #[default]
    DoBlock,
    BreakStmt,
    ContinueStmt,
    ReturnStmt,
    TypeDecl,
}

/// Same as the C++ `clvm::LocalVarDecl`.
#[derive(Clone, Debug, PartialEq)]
pub struct LocalVarDecl {
    pub name: Vec<u8>,
    pub line: i32,
    pub resolved_slot: i32,
    pub is_captured: bool,
    pub is_const: bool,
}

impl Default for LocalVarDecl {
    fn default() -> Self {
        Self {
            name: Vec::new(),
            line: 1,
            resolved_slot: -1,
            is_captured: false,
            is_const: false,
        }
    }
}

/// Same as the C++ `clvm::ElseIfBranchStmt`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ElseIfBranchStmt {
    pub condition: Option<Box<Expr>>,
    pub then_block: Option<Box<Block>>,
    pub line: i32,
}

/// Same as the C++ `clvm::FuncBody`.
#[derive(Clone, Debug, PartialEq)]
pub struct FuncBody {
    pub debug_name: Vec<u8>,
    pub line_defined: i32,
    pub last_line_defined: i32,
    pub has_self: bool,
    pub is_vararg: bool,
    pub params: Vec<LocalVarDecl>,
    pub body: Option<Box<Block>>,

    // Populated by ScopeResolver
    pub resolved_upvals: Vec<UpvalDesc>,
    pub max_local_slots: i32,
}

impl Default for FuncBody {
    fn default() -> Self {
        Self {
            debug_name: Vec::new(),
            line_defined: 1,
            last_line_defined: 1,
            has_self: false,
            is_vararg: false,
            params: Vec::new(),
            body: None,
            resolved_upvals: Vec::new(),
            max_local_slots: 0,
        }
    }
}

/// Same as the C++ `clvm::Block`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Block {
    pub stmts: Vec<Stmt>,
    pub line: i32,
}

/// Same as the C++ `clvm::Stmt`.
#[derive(Clone, Debug, PartialEq)]
pub struct Stmt {
    pub kind: StmtKind,
    pub line: i32,

    // LocalDecl / GenericFor vars
    pub vars: Vec<LocalVarDecl>,
    pub init_exprs: Vec<Expr>,

    // LocalFunc / FuncDecl
    pub local_func_var: LocalVarDecl,
    /// e.g. `{"a", "b", "c"}` for `function a.b.c()`
    pub func_name_path: Vec<Vec<u8>>,
    /// e.g. `"m"` for `function a.b:m()`
    pub method_name: Vec<u8>,
    pub func_root_resolved: ResolvedVar,
    pub func_body: Option<Box<FuncBody>>,
    pub attributes: Vec<Vec<u8>>,

    // Assign & CompoundAssign
    pub targets: Vec<Expr>,
    pub compound_target: Option<Box<Expr>>,
    pub compound_op: BinOp,
    pub compound_value: Option<Box<Expr>>,

    // ExprStmt (function call)
    pub call_expr: Option<Box<Expr>>,

    // IfStmt
    pub condition: Option<Box<Expr>>,
    pub then_block: Option<Box<Block>>,
    pub else_if_branches: Vec<ElseIfBranchStmt>,
    pub else_block: Option<Box<Block>>,

    // WhileStmt / RepeatStmt / DoBlock
    pub loop_body: Option<Box<Block>>,

    // NumericFor
    pub num_for_var: LocalVarDecl,
    pub for_start: Option<Box<Expr>>,
    pub for_limit: Option<Box<Expr>>,
    pub for_step: Option<Box<Expr>>,

    // ReturnStmt
    pub return_values: Vec<Expr>,

    // TypeDecl (parsed and discarded at runtime)
    pub type_alias_name: Vec<u8>,
    pub is_exported_type: bool,
}

impl Default for Stmt {
    fn default() -> Self {
        Self {
            kind: StmtKind::DoBlock,
            line: 1,
            vars: Vec::new(),
            init_exprs: Vec::new(),
            local_func_var: LocalVarDecl::default(),
            func_name_path: Vec::new(),
            method_name: Vec::new(),
            func_root_resolved: ResolvedVar::default(),
            func_body: None,
            attributes: Vec::new(),
            targets: Vec::new(),
            compound_target: None,
            compound_op: BinOp::Add,
            compound_value: None,
            call_expr: None,
            condition: None,
            then_block: None,
            else_if_branches: Vec::new(),
            else_block: None,
            loop_body: None,
            num_for_var: LocalVarDecl::default(),
            for_start: None,
            for_limit: None,
            for_step: None,
            return_values: Vec::new(),
            type_alias_name: Vec::new(),
            is_exported_type: false,
        }
    }
}

impl Stmt {
    /// Same as the C++ `Stmt(StmtKind k, int ln = 1)`.
    pub fn new(kind: StmtKind, line: i32) -> Self {
        Self {
            kind,
            line,
            ..Self::default()
        }
    }
}

// ============================================================================
// Parser
// ============================================================================

/// Luau parser over a [`Lexer`], mirroring the C++ `clvm::Parser`.
///
/// The C++ parser owns a reference to the lexer and throws on the first
/// error; this port borrows the lexer and returns [`CompileError`] values.
pub struct Parser<'a> {
    lex: &'a mut Lexer,
    cur: Token,
    loop_depth: i32,
    depth: usize,
}

/// The contextual keywords Luau accepts where a plain identifier is expected.
fn is_contextual_name(kind: TokKind) -> bool {
    matches!(
        kind,
        TokKind::Ident
            | TokKind::KwType
            | TokKind::KwTypeof
            | TokKind::KwExport
            | TokKind::KwContinue
    )
}

impl<'a> Parser<'a> {
    /// Same as the C++ `Parser(Lexer& lexer)`: takes the first token.
    pub fn new(lexer: &'a mut Lexer) -> Result<Self, CompileError> {
        let cur = lexer.next_token()?;
        Ok(Self {
            lex: lexer,
            cur,
            loop_depth: 0,
            depth: 0,
        })
    }
}

impl Parser<'_> {
    /// Parse a complete source string with the given chunk name.
    pub fn parse_source(source: &str, chunk_name: &str) -> Result<FuncBody, CompileError> {
        let mut lexer = Lexer::with_chunk_name(source, chunk_name);
        let mut parser = Parser::new(&mut lexer)?;
        parser.parse_chunk()
    }

    /// Same as the C++ `FuncBodyPtr Parser::parseChunk()`.
    pub fn parse_chunk(&mut self) -> Result<FuncBody, CompileError> {
        let mut root = FuncBody {
            debug_name: b"[main]".to_vec(),
            line_defined: 1,
            has_self: false,
            is_vararg: true,
            ..FuncBody::default()
        };
        root.body = Some(Box::new(self.parse_block()?));
        root.last_line_defined = self.cur.line;
        if !self.check(TokKind::Eof) {
            return Err(self.parse_error(format!(
                "unexpected token '{}' at top level",
                token_kind_name(self.cur.kind)
            )));
        }
        Ok(root)
    }

    fn advance(&mut self) -> Result<(), CompileError> {
        self.cur = self.lex.next_token()?;
        Ok(())
    }

    fn check(&self, kind: TokKind) -> bool {
        self.cur.kind == kind
    }

    fn check_ident(&self, text: &str) -> bool {
        self.cur.kind == TokKind::Ident && self.cur.lexeme.as_slice() == text.as_bytes()
    }

    fn match_tok(&mut self, kind: TokKind) -> Result<bool, CompileError> {
        if self.cur.kind == kind {
            self.advance()?;
            Ok(true)
        } else {
            Ok(false)
        }
    }

    fn expect(&mut self, kind: TokKind, err_msg: &str) -> Result<Token, CompileError> {
        if self.cur.kind != kind {
            return Err(self.parse_error(format!(
                "{err_msg} (got '{}')",
                token_kind_name(self.cur.kind)
            )));
        }
        let token = self.cur.clone();
        self.advance()?;
        Ok(token)
    }

    fn parse_error(&self, msg: impl Into<String>) -> CompileError {
        CompileError::new(self.lex.chunk_name().to_owned(), self.cur.line, msg)
    }

    fn parse_error_at(&self, tok: &Token, msg: impl Into<String>) -> CompileError {
        CompileError::new(self.lex.chunk_name().to_owned(), tok.line, msg)
    }

    fn is_block_follow(tok: &Token) -> bool {
        matches!(
            tok.kind,
            TokKind::Eof | TokKind::KwEnd | TokKind::KwElse | TokKind::KwElseif | TokKind::KwUntil
        )
    }

    /// Depth guard shared by every recursive entry point. The matching
    /// `self.depth -= 1` runs even when the recursive call fails.
    fn enter(&mut self) -> Result<(), CompileError> {
        self.depth += 1;
        if self.depth > MAX_SYNTAX_DEPTH {
            self.depth -= 1;
            return Err(self.parse_error("chunk has too many syntax levels"));
        }
        Ok(())
    }

    fn parse_block(&mut self) -> Result<Block, CompileError> {
        let mut blk = Block {
            line: self.cur.line,
            ..Block::default()
        };

        while !Self::is_block_follow(&self.cur) {
            if self.match_tok(TokKind::Semi)? {
                continue;
            }
            let is_term = matches!(
                self.cur.kind,
                TokKind::KwReturn | TokKind::KwBreak | TokKind::KwContinue
            );
            let st = self.parse_statement()?;
            blk.stmts.push(st);
            self.match_tok(TokKind::Semi)?;
            if is_term {
                break;
            }
        }
        Ok(blk)
    }

    fn parse_attribute_list(&mut self) -> Result<Vec<Vec<u8>>, CompileError> {
        let mut attrs = Vec::new();
        while self.match_tok(TokKind::At)? {
            if self.match_tok(TokKind::LBracket)? {
                // Luau @[attr1, attr2(...)] parameterized attributes
                while !self.check(TokKind::RBracket) && !self.check(TokKind::Eof) {
                    let attr_tok = self.expect(TokKind::Ident, "expected attribute name")?;
                    attrs.push(attr_tok.lexeme);
                    if self.match_tok(TokKind::LParen)? {
                        let mut depth = 1;
                        while depth > 0 && !self.check(TokKind::Eof) {
                            if self.match_tok(TokKind::LParen)? {
                                depth += 1;
                            } else if self.match_tok(TokKind::RParen)? {
                                depth -= 1;
                            } else {
                                self.advance()?;
                            }
                        }
                    }
                    if !self.match_tok(TokKind::Comma)? {
                        break;
                    }
                }
                self.expect(TokKind::RBracket, "expected ']' to close attribute list")?;
            } else {
                let attr_tok =
                    self.expect(TokKind::Ident, "expected attribute identifier after '@'")?;
                attrs.push(attr_tok.lexeme);
            }
        }
        Ok(attrs)
    }

    fn parse_statement(&mut self) -> Result<Stmt, CompileError> {
        self.enter()?;
        let result = self.parse_statement_impl();
        self.depth -= 1;
        result
    }

    fn parse_statement_impl(&mut self) -> Result<Stmt, CompileError> {
        if self.cur.kind == TokKind::Ident && self.cur.lexeme.as_slice() == b"const" {
            let next = self.lex.peek(0)?.kind;
            if next == TokKind::Ident {
                return self.parse_const_statement();
            }
        }
        if self.check(TokKind::At) {
            let attrs = self.parse_attribute_list()?;
            if self.check(TokKind::KwLocal) {
                return self.parse_local_statement(attrs);
            }
            if self.check(TokKind::KwFunction) {
                return self.parse_function_statement(attrs);
            }
            return Err(
                self.parse_error("attributes can only precede 'local function' or 'function'")
            );
        }

        match self.cur.kind {
            TokKind::KwLocal => self.parse_local_statement(Vec::new()),
            TokKind::KwFunction => self.parse_function_statement(Vec::new()),
            TokKind::KwIf => self.parse_if_statement(),
            TokKind::KwWhile => self.parse_while_statement(),
            TokKind::KwRepeat => self.parse_repeat_statement(),
            TokKind::KwFor => self.parse_for_statement(),
            TokKind::KwDo => self.parse_do_statement(),
            TokKind::KwReturn => self.parse_return_statement(),
            TokKind::KwBreak => self.parse_break_statement(),
            TokKind::KwContinue => self.parse_continue_statement(),
            TokKind::KwExport => {
                let next = self.lex.peek(0)?.kind;
                if next == TokKind::KwType {
                    self.advance()?; // consume 'export'
                    return self.parse_type_declaration(true);
                }
                self.parse_expr_or_assignment_statement()
            }
            TokKind::KwType => {
                // In Luau, 'type' is a contextual keyword when followed by an identifier.
                let next = self.lex.peek(0)?.kind;
                if next == TokKind::Ident || next == TokKind::KwFunction {
                    return self.parse_type_declaration(false);
                }
                self.parse_expr_or_assignment_statement()
            }
            _ => self.parse_expr_or_assignment_statement(),
        }
    }

    /// Reads one token that may be a contextual keyword or a plain identifier.
    fn take_name_token(&mut self, err_msg: &str) -> Result<Token, CompileError> {
        if is_contextual_name(self.cur.kind) {
            let tok = self.cur.clone();
            self.advance()?;
            Ok(tok)
        } else {
            self.expect(TokKind::Ident, err_msg)
        }
    }

    fn parse_local_statement(&mut self, attrs: Vec<Vec<u8>>) -> Result<Stmt, CompileError> {
        let ln = self.cur.line;
        self.expect(TokKind::KwLocal, "expected 'local'")?;

        if self.match_tok(TokKind::KwFunction)? {
            let name_tok = self.take_name_token("expected function name after 'local function'")?;
            let mut st = Stmt::new(StmtKind::LocalFunc, ln);
            st.attributes = attrs;
            st.local_func_var.name = name_tok.lexeme.clone();
            st.local_func_var.line = name_tok.line;
            st.func_body = Some(Box::new(self.parse_function_body(
                ln,
                &name_tok.lexeme,
                false,
            )?));
            return Ok(st);
        }

        if !attrs.is_empty() {
            return Err(
                self.parse_error("attributes cannot be applied to local variable declarations")
            );
        }

        let mut st = Stmt::new(StmtKind::LocalDecl, ln);
        loop {
            let v_tok = self.take_name_token("expected variable name in local declaration")?;
            let decl = LocalVarDecl {
                name: v_tok.lexeme,
                line: v_tok.line,
                ..LocalVarDecl::default()
            };
            st.vars.push(decl);

            if self.match_tok(TokKind::Colon)? {
                self.skip_type_annotation()?;
            }
            if !self.match_tok(TokKind::Comma)? {
                break;
            }
        }

        if self.match_tok(TokKind::Assign)? {
            loop {
                st.init_exprs.push(self.parse_expression()?);
                if !self.match_tok(TokKind::Comma)? {
                    break;
                }
            }
        }
        Ok(st)
    }

    fn parse_const_statement(&mut self) -> Result<Stmt, CompileError> {
        let ln = self.cur.line;
        self.advance()?; // consume contextual 'const'

        let mut st = Stmt::new(StmtKind::LocalDecl, ln);
        loop {
            let v_tok = self.take_name_token("expected variable name in const declaration")?;
            let decl = LocalVarDecl {
                name: v_tok.lexeme,
                line: v_tok.line,
                is_const: true,
                ..LocalVarDecl::default()
            };
            st.vars.push(decl);

            if self.match_tok(TokKind::Colon)? {
                self.skip_type_annotation()?;
            }
            if !self.match_tok(TokKind::Comma)? {
                break;
            }
        }

        if !self.match_tok(TokKind::Assign)? {
            return Err(self.parse_error("expected '=' in const declaration"));
        }
        loop {
            st.init_exprs.push(self.parse_expression()?);
            if !self.match_tok(TokKind::Comma)? {
                break;
            }
        }
        Ok(st)
    }

    fn parse_function_statement(&mut self, attrs: Vec<Vec<u8>>) -> Result<Stmt, CompileError> {
        let ln = self.cur.line;
        self.expect(TokKind::KwFunction, "expected 'function'")?;

        let mut st = Stmt::new(StmtKind::FuncDecl, ln);
        st.attributes = attrs;

        let root_tok = self.take_name_token("expected function name")?;
        st.func_name_path.push(root_tok.lexeme.clone());

        let mut dbg_name = root_tok.lexeme;
        while self.match_tok(TokKind::Dot)? {
            let field_tok = self.take_name_token("expected field name after '.'")?;
            st.func_name_path.push(field_tok.lexeme.clone());
            dbg_name.push(b'.');
            dbg_name.extend_from_slice(&field_tok.lexeme);
        }

        let mut has_self = false;
        if self.match_tok(TokKind::Colon)? {
            let meth_tok = self.take_name_token("expected method name after ':'")?;
            st.method_name = meth_tok.lexeme.clone();
            dbg_name.push(b':');
            dbg_name.extend_from_slice(&meth_tok.lexeme);
            has_self = true;
        }

        st.func_body = Some(Box::new(self.parse_function_body(ln, &dbg_name, has_self)?));
        Ok(st)
    }

    fn parse_function_body(
        &mut self,
        def_line: i32,
        debug_name: &[u8],
        has_implicit_self: bool,
    ) -> Result<FuncBody, CompileError> {
        // The C++ parser resets loopDepth_ for the duration of the body via RAII.
        let saved_loop_depth = self.loop_depth;
        self.loop_depth = 0;
        let result = self.parse_function_body_impl(def_line, debug_name, has_implicit_self);
        self.loop_depth = saved_loop_depth;
        result
    }

    fn parse_function_body_impl(
        &mut self,
        def_line: i32,
        debug_name: &[u8],
        has_implicit_self: bool,
    ) -> Result<FuncBody, CompileError> {
        let mut func = FuncBody {
            debug_name: debug_name.to_vec(),
            line_defined: def_line,
            has_self: has_implicit_self,
            ..FuncBody::default()
        };

        if has_implicit_self {
            func.params.push(LocalVarDecl {
                name: b"self".to_vec(),
                line: def_line,
                ..LocalVarDecl::default()
            });
        }

        self.skip_optional_generic_type_params()?;
        self.expect(TokKind::LParen, "expected '(' in function parameter list")?;

        if !self.check(TokKind::RParen) {
            loop {
                if self.match_tok(TokKind::Ellipsis)? {
                    func.is_vararg = true;
                    if self.match_tok(TokKind::Colon)? {
                        self.skip_type_annotation()?;
                    }
                    break;
                }
                let p_tok = self.take_name_token("expected parameter name or '...'")?;
                func.params.push(LocalVarDecl {
                    name: p_tok.lexeme,
                    line: p_tok.line,
                    ..LocalVarDecl::default()
                });

                if self.match_tok(TokKind::Colon)? {
                    self.skip_type_annotation()?;
                }
                if !self.match_tok(TokKind::Comma)? {
                    break;
                }
            }
        }

        self.expect(TokKind::RParen, "expected ')' after function parameters")?;

        if self.match_tok(TokKind::Colon)? {
            // Optional return type annotation (type pack `(A, B)`, `...T` or `T...`).
            if self.check(TokKind::LParen) {
                self.skip_type_list_in_parens()?;
            } else if self.match_tok(TokKind::Ellipsis)? {
                self.skip_type_annotation()?;
            } else {
                self.skip_type_annotation()?;
                if self.check(TokKind::Ellipsis) {
                    self.advance()?;
                }
            }
        }

        func.body = Some(Box::new(self.parse_block()?));
        func.last_line_defined = self.cur.line;
        self.expect(TokKind::KwEnd, "expected 'end' to close function body")?;
        Ok(func)
    }

    fn parse_if_statement(&mut self) -> Result<Stmt, CompileError> {
        let ln = self.cur.line;
        self.expect(TokKind::KwIf, "expected 'if'")?;
        let mut st = Stmt::new(StmtKind::IfStmt, ln);
        st.condition = Some(Box::new(self.parse_expression()?));
        self.expect(TokKind::KwThen, "expected 'then' after 'if' condition")?;
        st.then_block = Some(Box::new(self.parse_block()?));

        while self.match_tok(TokKind::KwElseif)? {
            let line = self.cur.line;
            let condition = Box::new(self.parse_expression()?);
            self.expect(TokKind::KwThen, "expected 'then' after 'elseif' condition")?;
            let then_block = Box::new(self.parse_block()?);
            st.else_if_branches.push(ElseIfBranchStmt {
                condition: Some(condition),
                then_block: Some(then_block),
                line,
            });
        }

        if self.match_tok(TokKind::KwElse)? {
            st.else_block = Some(Box::new(self.parse_block()?));
        }

        self.expect(TokKind::KwEnd, "expected 'end' to close 'if' statement")?;
        Ok(st)
    }

    fn parse_while_statement(&mut self) -> Result<Stmt, CompileError> {
        let ln = self.cur.line;
        self.expect(TokKind::KwWhile, "expected 'while'")?;
        let mut st = Stmt::new(StmtKind::WhileStmt, ln);
        st.condition = Some(Box::new(self.parse_expression()?));
        self.expect(TokKind::KwDo, "expected 'do' after 'while' condition")?;
        self.loop_depth += 1;
        let body = self.parse_block();
        self.loop_depth -= 1;
        st.loop_body = Some(Box::new(body?));
        self.expect(TokKind::KwEnd, "expected 'end' to close 'while' loop")?;
        Ok(st)
    }

    fn parse_repeat_statement(&mut self) -> Result<Stmt, CompileError> {
        let ln = self.cur.line;
        self.expect(TokKind::KwRepeat, "expected 'repeat'")?;
        let mut st = Stmt::new(StmtKind::RepeatStmt, ln);
        self.loop_depth += 1;
        let body = self.parse_block();
        self.loop_depth -= 1;
        st.loop_body = Some(Box::new(body?));
        self.expect(TokKind::KwUntil, "expected 'until' to close 'repeat' loop")?;
        st.condition = Some(Box::new(self.parse_expression()?));
        Ok(st)
    }

    fn parse_for_statement(&mut self) -> Result<Stmt, CompileError> {
        let ln = self.cur.line;
        self.expect(TokKind::KwFor, "expected 'for'")?;

        let first_var = self.take_name_token("expected loop variable name after 'for'")?;

        if self.match_tok(TokKind::Colon)? {
            self.skip_type_annotation()?;
        }

        if self.match_tok(TokKind::Assign)? {
            // Numeric for: for i = start, limit [, step] do ... end
            let mut st = Stmt::new(StmtKind::NumericFor, ln);
            st.num_for_var = LocalVarDecl {
                name: first_var.lexeme,
                line: first_var.line,
                ..LocalVarDecl::default()
            };
            st.for_start = Some(Box::new(self.parse_expression()?));
            self.expect(TokKind::Comma, "expected ',' in numeric 'for' loop")?;
            st.for_limit = Some(Box::new(self.parse_expression()?));
            if self.match_tok(TokKind::Comma)? {
                st.for_step = Some(Box::new(self.parse_expression()?));
            }
            self.expect(TokKind::KwDo, "expected 'do' in numeric 'for' loop")?;
            self.loop_depth += 1;
            let body = self.parse_block();
            self.loop_depth -= 1;
            st.loop_body = Some(Box::new(body?));
            self.expect(TokKind::KwEnd, "expected 'end' to close 'for' loop")?;
            return Ok(st);
        }

        // Generic for: for k, v in exprlist do ... end
        let mut st = Stmt::new(StmtKind::GenericFor, ln);
        st.vars.push(LocalVarDecl {
            name: first_var.lexeme,
            line: first_var.line,
            ..LocalVarDecl::default()
        });

        while self.match_tok(TokKind::Comma)? {
            let nv = self.take_name_token("expected variable name in generic 'for'")?;
            if self.match_tok(TokKind::Colon)? {
                self.skip_type_annotation()?;
            }
            st.vars.push(LocalVarDecl {
                name: nv.lexeme,
                line: nv.line,
                ..LocalVarDecl::default()
            });
        }

        self.expect(TokKind::KwIn, "expected 'in' or '=' in 'for' loop")?;
        loop {
            st.init_exprs.push(self.parse_expression()?);
            if !self.match_tok(TokKind::Comma)? {
                break;
            }
        }

        self.expect(TokKind::KwDo, "expected 'do' after generic 'for' iterators")?;
        self.loop_depth += 1;
        let body = self.parse_block();
        self.loop_depth -= 1;
        st.loop_body = Some(Box::new(body?));
        self.expect(TokKind::KwEnd, "expected 'end' to close generic 'for' loop")?;
        Ok(st)
    }

    fn parse_do_statement(&mut self) -> Result<Stmt, CompileError> {
        let ln = self.cur.line;
        self.expect(TokKind::KwDo, "expected 'do'")?;
        let mut st = Stmt::new(StmtKind::DoBlock, ln);
        st.loop_body = Some(Box::new(self.parse_block()?));
        self.expect(TokKind::KwEnd, "expected 'end' to close 'do' block")?;
        Ok(st)
    }

    fn parse_return_statement(&mut self) -> Result<Stmt, CompileError> {
        let ln = self.cur.line;
        self.expect(TokKind::KwReturn, "expected 'return'")?;
        let mut st = Stmt::new(StmtKind::ReturnStmt, ln);
        if !Self::is_block_follow(&self.cur) && !self.check(TokKind::Semi) {
            loop {
                st.return_values.push(self.parse_expression()?);
                if !self.match_tok(TokKind::Comma)? {
                    break;
                }
            }
        }
        Ok(st)
    }

    fn parse_break_statement(&mut self) -> Result<Stmt, CompileError> {
        let ln = self.cur.line;
        let t = self.expect(TokKind::KwBreak, "expected 'break'")?;
        if self.loop_depth <= 0 {
            return Err(self.parse_error_at(&t, "'break' outside of loop"));
        }
        Ok(Stmt::new(StmtKind::BreakStmt, ln))
    }

    fn parse_continue_statement(&mut self) -> Result<Stmt, CompileError> {
        let ln = self.cur.line;
        // In Luau, `continue` can also be a variable/function name when
        // followed by `=`, `(`, etc.
        let next = self.lex.peek(0)?.kind;
        if matches!(
            next,
            TokKind::Assign
                | TokKind::PlusEq
                | TokKind::MinusEq
                | TokKind::StarEq
                | TokKind::SlashEq
                | TokKind::FloorDivEq
                | TokKind::PercentEq
                | TokKind::CaretEq
                | TokKind::ConcatEq
                | TokKind::LParen
                | TokKind::Dot
                | TokKind::Colon
                | TokKind::LBracket
                | TokKind::Comma
                | TokKind::String
                | TokKind::LBrace
        ) {
            return self.parse_expr_or_assignment_statement();
        }
        let t = self.expect(TokKind::KwContinue, "expected 'continue'")?;
        if self.loop_depth <= 0 {
            return Err(self.parse_error_at(&t, "'continue' outside of loop"));
        }
        Ok(Stmt::new(StmtKind::ContinueStmt, ln))
    }

    fn parse_type_declaration(&mut self, is_exported: bool) -> Result<Stmt, CompileError> {
        let ln = self.cur.line;
        self.expect(TokKind::KwType, "expected 'type'")?;

        if self.match_tok(TokKind::KwFunction)? {
            // Luau `type function foo(...) ... end`: the body is parsed and discarded.
            self.expect(TokKind::Ident, "expected type function name")?;
            let _dummy = self.parse_function_body(ln, b"[type_function]", false)?;
            let mut st = Stmt::new(StmtKind::TypeDecl, ln);
            st.type_alias_name = b"[type_function]".to_vec();
            st.is_exported_type = is_exported;
            return Ok(st);
        }

        let name_tok = if self.cur.kind == TokKind::Ident || self.cur.is_keyword() {
            let tok = self.cur.clone();
            self.advance()?;
            tok
        } else {
            self.expect(TokKind::Ident, "expected type alias name")?
        };

        self.skip_optional_generic_type_params_with_defaults()?;
        self.expect(TokKind::Assign, "expected '=' in type declaration")?;
        self.skip_type_annotation()?;

        let mut st = Stmt::new(StmtKind::TypeDecl, ln);
        st.type_alias_name = name_tok.lexeme;
        st.is_exported_type = is_exported;
        Ok(st)
    }

    fn is_lvalue(e: &Expr) -> bool {
        matches!(e.kind, ExprKind::Ident | ExprKind::Index | ExprKind::Field)
    }

    fn compound_assign_op(kind: TokKind) -> Option<BinOp> {
        match kind {
            TokKind::PlusEq => Some(BinOp::Add),
            TokKind::MinusEq => Some(BinOp::Sub),
            TokKind::StarEq => Some(BinOp::Mul),
            TokKind::SlashEq => Some(BinOp::Div),
            TokKind::FloorDivEq => Some(BinOp::IDiv),
            TokKind::PercentEq => Some(BinOp::Mod),
            TokKind::CaretEq => Some(BinOp::Pow),
            TokKind::ConcatEq => Some(BinOp::Concat),
            _ => None,
        }
    }

    fn parse_expr_or_assignment_statement(&mut self) -> Result<Stmt, CompileError> {
        let ln = self.cur.line;
        let first = self.parse_suffixed_expression()?;

        // Compound assignment: target += expr
        if let Some(comp_op) = Self::compound_assign_op(self.cur.kind) {
            if !Self::is_lvalue(&first) {
                return Err(self.parse_error("invalid left-hand side in compound assignment"));
            }
            self.advance()?; // consume += etc.
            let mut st = Stmt::new(StmtKind::CompoundAssign, ln);
            st.compound_target = Some(Box::new(first));
            st.compound_op = comp_op;
            st.compound_value = Some(Box::new(self.parse_expression()?));
            return Ok(st);
        }

        // Standard single or multi-assignment: a, b = x, y
        if self.check(TokKind::Assign) || self.check(TokKind::Comma) {
            if !Self::is_lvalue(&first) {
                return Err(self.parse_error("syntax error: invalid assignment target"));
            }
            let mut st = Stmt::new(StmtKind::Assign, ln);
            st.targets.push(first);
            while self.match_tok(TokKind::Comma)? {
                let next_target = self.parse_suffixed_expression()?;
                if !Self::is_lvalue(&next_target) {
                    return Err(self.parse_error("syntax error: invalid assignment target in list"));
                }
                st.targets.push(next_target);
            }
            self.expect(TokKind::Assign, "expected '=' in assignment statement")?;
            loop {
                st.init_exprs.push(self.parse_expression()?);
                if !self.match_tok(TokKind::Comma)? {
                    break;
                }
            }
            return Ok(st);
        }

        // Otherwise it must be a function or method call statement.
        if matches!(first.kind, ExprKind::Call | ExprKind::MethodCall) {
            let mut st = Stmt::new(StmtKind::ExprStmt, ln);
            st.call_expr = Some(Box::new(first));
            return Ok(st);
        }

        Err(self.parse_error("Incomplete statement: expected assignment or a function call"))
    }

    // ========================================================================
    // Expression Parsing
    // ========================================================================

    fn binary_precedence(kind: TokKind) -> Option<(BinOp, i32, bool)> {
        let (op, prec, right_assoc) = match kind {
            TokKind::KwOr => (BinOp::Or, 1, false),
            TokKind::KwAnd => (BinOp::And, 2, false),
            TokKind::Lt => (BinOp::Lt, 3, false),
            TokKind::Gt => (BinOp::Gt, 3, false),
            TokKind::Le => (BinOp::Le, 3, false),
            TokKind::Ge => (BinOp::Ge, 3, false),
            TokKind::Neq => (BinOp::Neq, 3, false),
            TokKind::Eq => (BinOp::Eq, 3, false),
            TokKind::Concat => (BinOp::Concat, 4, true),
            TokKind::Plus => (BinOp::Add, 5, false),
            TokKind::Minus => (BinOp::Sub, 5, false),
            TokKind::Star => (BinOp::Mul, 6, false),
            TokKind::Slash => (BinOp::Div, 6, false),
            TokKind::FloorDiv => (BinOp::IDiv, 6, false),
            TokKind::Percent => (BinOp::Mod, 6, false),
            TokKind::Caret => (BinOp::Pow, 8, true),
            _ => return None,
        };
        Some((op, prec, right_assoc))
    }

    fn parse_expression(&mut self) -> Result<Expr, CompileError> {
        self.parse_sub_expression(1)
    }

    fn parse_sub_expression(&mut self, min_prec: i32) -> Result<Expr, CompileError> {
        self.enter()?;
        let result = self.parse_sub_expression_impl(min_prec);
        self.depth -= 1;
        result
    }

    fn parse_sub_expression_impl(&mut self, min_prec: i32) -> Result<Expr, CompileError> {
        let ln = self.cur.line;
        let col = self.cur.column;

        // Unary prefix operators (precedence 7).
        let mut left = if self.match_tok(TokKind::KwNot)? {
            let mut u = Expr::new(ExprKind::Unary, ln, col);
            u.un_op = UnOp::Not;
            u.lhs = Some(Box::new(self.parse_sub_expression(7)?));
            u
        } else if self.match_tok(TokKind::Minus)? {
            let mut u = Expr::new(ExprKind::Unary, ln, col);
            u.un_op = UnOp::Neg;
            u.lhs = Some(Box::new(self.parse_sub_expression(7)?));
            u
        } else if self.match_tok(TokKind::Hash)? {
            let mut u = Expr::new(ExprKind::Unary, ln, col);
            u.un_op = UnOp::Len;
            u.lhs = Some(Box::new(self.parse_sub_expression(7)?));
            u
        } else {
            self.parse_simple_expression()?
        };

        // Type assertion `expr :: Type` binds tightly (same level as unary/power).
        while self.match_tok(TokKind::ColonColon)? {
            self.skip_type_annotation()?;
            let mut ta = Expr::new(ExprKind::TypeAssertion, left.line, left.column);
            ta.lhs = Some(Box::new(left));
            left = ta;
        }

        while let Some((bop, prec, right_assoc)) = Self::binary_precedence(self.cur.kind) {
            if prec < min_prec {
                break;
            }

            let op_line = self.cur.line;
            let op_col = self.cur.column;
            self.advance()?; // consume binary operator

            let next_min_prec = if right_assoc { prec } else { prec + 1 };
            let right = self.parse_sub_expression(next_min_prec)?;

            let mut bin = Expr::new(ExprKind::Binary, op_line, op_col);
            bin.bin_op = bop;
            bin.lhs = Some(Box::new(left));
            bin.rhs = Some(Box::new(right));
            left = bin;
        }

        Ok(left)
    }

    fn parse_simple_expression(&mut self) -> Result<Expr, CompileError> {
        let ln = self.cur.line;
        let col = self.cur.column;

        match self.cur.kind {
            TokKind::Number => {
                let mut e = Expr::new(ExprKind::Number, ln, col);
                e.num_val = self.cur.num_val;
                self.advance()?;
                Ok(e)
            }
            TokKind::String | TokKind::InterpSimple => {
                let mut e = Expr::new(ExprKind::String, ln, col);
                e.str_val = self.cur.lexeme.clone();
                self.advance()?;
                Ok(e)
            }
            TokKind::InterpBegin => self.parse_interp_string_expression(),
            TokKind::KwNil => {
                self.advance()?;
                Ok(Expr::new(ExprKind::Nil, ln, col))
            }
            TokKind::KwTrue => {
                self.advance()?;
                let mut e = Expr::new(ExprKind::Bool, ln, col);
                e.bool_val = true;
                Ok(e)
            }
            TokKind::KwFalse => {
                self.advance()?;
                let mut e = Expr::new(ExprKind::Bool, ln, col);
                e.bool_val = false;
                Ok(e)
            }
            TokKind::Ellipsis => {
                self.advance()?;
                Ok(Expr::new(ExprKind::Vararg, ln, col))
            }
            TokKind::LBrace => self.parse_table_constructor(),
            TokKind::At => {
                let attrs = self.parse_attribute_list()?;
                let fn_line = self.cur.line;
                self.expect(
                    TokKind::KwFunction,
                    "expected 'function' after attributes in expression",
                )?;
                let mut e = Expr::new(ExprKind::FunctionExpr, fn_line, col);
                e.attributes = attrs;
                e.func_body = Some(Box::new(self.parse_function_body(
                    fn_line,
                    b"[anonymous]",
                    false,
                )?));
                Ok(e)
            }
            TokKind::KwFunction => {
                self.advance()?;
                let mut e = Expr::new(ExprKind::FunctionExpr, ln, col);
                e.func_body = Some(Box::new(self.parse_function_body(
                    ln,
                    b"[anonymous]",
                    false,
                )?));
                Ok(e)
            }
            TokKind::KwIf => self.parse_if_expression(),
            _ => self.parse_suffixed_expression(),
        }
    }

    fn parse_if_expression(&mut self) -> Result<Expr, CompileError> {
        let ln = self.cur.line;
        let col = self.cur.column;
        self.expect(TokKind::KwIf, "expected 'if'")?;

        let mut e = Expr::new(ExprKind::IfExpr, ln, col);
        e.cond_expr = Some(Box::new(self.parse_expression()?));
        self.expect(TokKind::KwThen, "expected 'then' in if-expression")?;
        e.then_expr = Some(Box::new(self.parse_expression()?));

        while self.match_tok(TokKind::KwElseif)? {
            let line = self.cur.line;
            let condition = Box::new(self.parse_expression()?);
            self.expect(
                TokKind::KwThen,
                "expected 'then' after 'elseif' in if-expression",
            )?;
            let then_expr = Box::new(self.parse_expression()?);
            e.else_if_exprs.push(ElseIfBranchExpr {
                condition: Some(condition),
                then_expr: Some(then_expr),
                line,
            });
        }

        self.expect(TokKind::KwElse, "expected 'else' in if-expression")?;
        e.else_expr = Some(Box::new(self.parse_expression()?));
        Ok(e)
    }

    fn parse_interp_string_expression(&mut self) -> Result<Expr, CompileError> {
        let ln = self.cur.line;
        let col = self.cur.column;
        let beg = self.expect(TokKind::InterpBegin, "expected interpolated string start")?;

        let mut e = Expr::new(ExprKind::InterpString, ln, col);
        e.interp_segments.push(beg.lexeme);

        loop {
            e.interp_exprs.push(self.parse_expression()?);
            if self.check(TokKind::InterpMid) {
                e.interp_segments.push(self.cur.lexeme.clone());
                self.advance()?;
            } else if self.check(TokKind::InterpEnd) {
                e.interp_segments.push(self.cur.lexeme.clone());
                self.advance()?;
                break;
            } else {
                return Err(self.parse_error(format!(
                    "expected '}}' in interpolated string (got '{}')",
                    token_kind_name(self.cur.kind)
                )));
            }
        }
        Ok(e)
    }

    fn parse_table_constructor(&mut self) -> Result<Expr, CompileError> {
        let ln = self.cur.line;
        let col = self.cur.column;
        self.expect(TokKind::LBrace, "expected '{'")?;

        let mut tab = Expr::new(ExprKind::TableCtor, ln, col);
        while !self.check(TokKind::RBrace) && !self.check(TokKind::Eof) {
            let mut f = TableField {
                line: self.cur.line,
                ..TableField::default()
            };

            if self.match_tok(TokKind::LBracket)? {
                f.key = Some(Box::new(self.parse_expression()?));
                self.expect(TokKind::RBracket, "expected ']' in table key")?;
                self.expect(
                    TokKind::Assign,
                    "expected '=' after '[key]' in table constructor",
                )?;
                f.value = Some(Box::new(self.parse_expression()?));
            } else if is_contextual_name(self.cur.kind) && self.lex.peek(0)?.kind == TokKind::Assign
            {
                f.field_name = self.cur.lexeme.clone();
                self.advance()?; // consume field identifier
                self.expect(TokKind::Assign, "expected '='")?;
                f.value = Some(Box::new(self.parse_expression()?));
            } else {
                f.value = Some(Box::new(self.parse_expression()?));
            }

            tab.table_fields.push(f);

            if !self.match_tok(TokKind::Comma)? && !self.match_tok(TokKind::Semi)? {
                break;
            }
        }

        self.expect(TokKind::RBrace, "expected '}' to close table constructor")?;
        Ok(tab)
    }

    fn parse_primary_expression(&mut self) -> Result<Expr, CompileError> {
        let ln = self.cur.line;
        let col = self.cur.column;

        if self.match_tok(TokKind::LParen)? {
            let inner = self.parse_expression()?;
            self.expect(TokKind::RParen, "expected ')'")?;
            let mut p = Expr::new(ExprKind::Paren, ln, col);
            p.lhs = Some(Box::new(inner));
            return Ok(p);
        }

        if is_contextual_name(self.cur.kind) {
            let mut id = Expr::new(ExprKind::Ident, ln, col);
            id.name = self.cur.lexeme.clone();
            self.advance()?;
            return Ok(id);
        }

        let shown: Cow<'_, str> = if self.cur.lexeme.is_empty() {
            Cow::Borrowed(token_kind_name(self.cur.kind))
        } else {
            bytes_to_text(&self.cur.lexeme)
        };
        Err(self.parse_error(format!("unexpected symbol '{shown}'")))
    }

    fn parse_call_args(&mut self) -> Result<Vec<Expr>, CompileError> {
        let mut args = Vec::new();
        if self.match_tok(TokKind::LParen)? {
            if !self.check(TokKind::RParen) {
                loop {
                    args.push(self.parse_expression()?);
                    if !self.match_tok(TokKind::Comma)? {
                        break;
                    }
                }
            }
            self.expect(TokKind::RParen, "expected ')' to close function arguments")?;
            return Ok(args);
        }
        if self.check(TokKind::LBrace) {
            args.push(self.parse_table_constructor()?);
            return Ok(args);
        }
        if self.check(TokKind::String) || self.check(TokKind::InterpSimple) {
            let mut s = Expr::new(ExprKind::String, self.cur.line, self.cur.column);
            s.str_val = self.cur.lexeme.clone();
            self.advance()?;
            args.push(s);
            return Ok(args);
        }
        if self.check(TokKind::InterpBegin) {
            args.push(self.parse_interp_string_expression()?);
            return Ok(args);
        }
        Err(self.parse_error("expected function arguments"))
    }

    fn parse_suffixed_expression(&mut self) -> Result<Expr, CompileError> {
        let mut base = self.parse_primary_expression()?;

        loop {
            let ln = self.cur.line;
            let col = self.cur.column;

            if self.match_tok(TokKind::Dot)? {
                if !is_contextual_name(self.cur.kind) {
                    return Err(self.parse_error("expected field name after '.'"));
                }
                let field = self.cur.lexeme.clone();
                self.advance()?;
                let mut f = Expr::new(ExprKind::Field, ln, col);
                f.base_expr = Some(Box::new(base));
                f.member_name = field;
                base = f;
            } else if self.match_tok(TokKind::LBracket)? {
                let idx = self.parse_expression()?;
                self.expect(TokKind::RBracket, "expected ']' after index expression")?;
                let mut ix = Expr::new(ExprKind::Index, ln, col);
                ix.base_expr = Some(Box::new(base));
                ix.index_expr = Some(Box::new(idx));
                base = ix;
            } else if self.match_tok(TokKind::Colon)? {
                if !is_contextual_name(self.cur.kind) {
                    return Err(self.parse_error("expected method name after ':'"));
                }
                let meth = self.cur.lexeme.clone();
                self.advance()?;
                let mut mc = Expr::new(ExprKind::MethodCall, ln, col);
                mc.base_expr = Some(Box::new(base));
                mc.member_name = meth;
                mc.call_args = self.parse_call_args()?;
                base = mc;
            } else if self.check(TokKind::LParen)
                || self.check(TokKind::String)
                || self.check(TokKind::InterpSimple)
                || self.check(TokKind::InterpBegin)
                || self.check(TokKind::LBrace)
            {
                let mut c = Expr::new(ExprKind::Call, ln, col);
                c.base_expr = Some(Box::new(base));
                c.call_args = self.parse_call_args()?;
                base = c;
            } else {
                break;
            }
        }

        Ok(base)
    }

    // ========================================================================
    // Luau Type Annotation Grammar (Full Type Syntax Consumer)
    // ========================================================================

    fn skip_optional_generic_type_params(&mut self) -> Result<(), CompileError> {
        if !self.match_tok(TokKind::Lt)? {
            return Ok(());
        }
        let mut depth = 1;
        while depth > 0 && !self.check(TokKind::Eof) {
            if self.match_tok(TokKind::Lt)? {
                depth += 1;
            } else if self.match_tok(TokKind::Gt)? {
                depth -= 1;
            } else if self.match_tok(TokKind::Ge)? {
                // The lexer may produce `>=` inside a nested generic.
                depth -= 1;
            } else {
                self.advance()?;
            }
        }
        Ok(())
    }

    fn skip_optional_generic_type_params_with_defaults(&mut self) -> Result<(), CompileError> {
        if !self.match_tok(TokKind::Lt)? {
            return Ok(());
        }
        while !self.check(TokKind::Gt) && !self.check(TokKind::Eof) {
            if self.cur.kind == TokKind::Ident || self.cur.is_keyword() {
                self.advance()?;
                if self.match_tok(TokKind::Ellipsis)? {
                    // Generic type pack `T...`
                }
                if self.match_tok(TokKind::Assign)? {
                    if self.check(TokKind::LParen) {
                        self.skip_type_list_in_parens()?;
                    } else {
                        self.skip_type_annotation()?;
                    }
                }
            } else {
                self.advance()?;
            }
            if !self.match_tok(TokKind::Comma)? {
                break;
            }
        }
        self.expect(
            TokKind::Gt,
            "expected '>' to close generic type parameter list",
        )?;
        Ok(())
    }

    fn skip_type_annotation(&mut self) -> Result<(), CompileError> {
        self.enter()?;
        let result = self.skip_type_annotation_impl();
        self.depth -= 1;
        result
    }

    fn skip_type_annotation_impl(&mut self) -> Result<(), CompileError> {
        // Leading union '|' or intersection '&' is valid in Luau.
        self.match_tok(TokKind::Pipe)?;
        self.match_tok(TokKind::Amp)?;

        self.skip_simple_type()?;

        while self.check(TokKind::Pipe) || self.check(TokKind::Amp) || self.check(TokKind::Question)
        {
            if self.match_tok(TokKind::Question)? {
                continue;
            }
            self.advance()?; // consume '|' or '&'
            self.skip_simple_type()?;
        }
        Ok(())
    }

    fn skip_simple_type(&mut self) -> Result<(), CompileError> {
        if self.match_tok(TokKind::KwNil)?
            || self.match_tok(TokKind::KwTrue)?
            || self.match_tok(TokKind::KwFalse)?
            || self.match_tok(TokKind::String)?
        {
            self.match_tok(TokKind::Question)?;
            return Ok(());
        }

        if self.match_tok(TokKind::KwTypeof)? {
            self.expect(TokKind::LParen, "expected '(' after 'typeof'")?;
            let _e = self.parse_expression()?;
            self.expect(TokKind::RParen, "expected ')' after 'typeof(expr)'")?;
            self.match_tok(TokKind::Question)?;
            return Ok(());
        }

        if self.check(TokKind::LBrace) {
            self.skip_table_type()?;
            self.match_tok(TokKind::Question)?;
            return Ok(());
        }

        if self.check(TokKind::Lt) || self.check(TokKind::LParen) {
            self.skip_function_type()?;
            return Ok(());
        }

        if self.match_tok(TokKind::Ellipsis)? {
            self.skip_simple_type()?;
            return Ok(());
        }

        if self.cur.kind == TokKind::Ident || self.cur.is_keyword() {
            self.advance()?;
            while self.match_tok(TokKind::Dot)? {
                if self.cur.kind == TokKind::Ident || self.cur.is_keyword() {
                    self.advance()?;
                } else {
                    self.expect(TokKind::Ident, "expected type name after '.'")?;
                }
            }
            if self.check(TokKind::Lt) {
                self.skip_type_params_instantiation()?;
            }
            self.match_tok(TokKind::Ellipsis)?;
            self.match_tok(TokKind::Question)?;
            return Ok(());
        }

        Err(self.parse_error(format!(
            "expected type annotation (got '{}')",
            token_kind_name(self.cur.kind)
        )))
    }

    fn skip_type_params_instantiation(&mut self) -> Result<(), CompileError> {
        self.expect(TokKind::Lt, "expected '<'")?;
        while !self.check(TokKind::Gt) && !self.check(TokKind::Eof) {
            if self.check(TokKind::LParen) {
                self.skip_type_list_in_parens()?;
            } else {
                self.skip_type_annotation()?;
                self.match_tok(TokKind::Ellipsis)?;
            }
            if !self.match_tok(TokKind::Comma)? {
                break;
            }
        }
        self.expect(TokKind::Gt, "expected '>' to close generic type arguments")?;
        Ok(())
    }

    fn skip_table_type(&mut self) -> Result<(), CompileError> {
        self.expect(TokKind::LBrace, "expected '{' in table type")?;
        while !self.check(TokKind::RBrace) && !self.check(TokKind::Eof) {
            // Optional `read` or `write` modifier in Luau table types.
            if (self.check_ident("read") || self.check_ident("write"))
                && (self.lex.peek(0)?.kind == TokKind::Ident
                    || self.lex.peek(0)?.kind == TokKind::LBracket)
            {
                self.advance()?;
            }

            if self.match_tok(TokKind::LBracket)? {
                self.skip_type_annotation()?;
                self.expect(TokKind::RBracket, "expected ']' in table indexer type")?;
                self.expect(TokKind::Colon, "expected ':' after table indexer")?;
                self.skip_type_annotation()?;
            } else if (self.cur.kind == TokKind::Ident || self.cur.is_keyword())
                && self.lex.peek(0)?.kind == TokKind::Colon
            {
                self.advance()?; // property name
                self.expect(TokKind::Colon, "expected ':'")?;
                self.skip_type_annotation()?;
            } else {
                // Array shorthand `{ T }`
                self.skip_type_annotation()?;
            }

            if !self.match_tok(TokKind::Comma)? && !self.match_tok(TokKind::Semi)? {
                break;
            }
        }
        self.expect(TokKind::RBrace, "expected '}' to close table type")?;
        Ok(())
    }

    fn skip_type_list_in_parens(&mut self) -> Result<(), CompileError> {
        self.expect(TokKind::LParen, "expected '('")?;
        if !self.check(TokKind::RParen) {
            loop {
                if self.match_tok(TokKind::Ellipsis)? {
                    self.skip_type_annotation()?;
                    break;
                }
                if (self.cur.kind == TokKind::Ident || self.cur.is_keyword())
                    && self.lex.peek(0)?.kind == TokKind::Colon
                {
                    self.advance()?; // named param `x: T`
                    self.expect(TokKind::Colon, "expected ':'")?;
                }
                self.skip_type_annotation()?;
                if self.match_tok(TokKind::Ellipsis)? {
                    break;
                }
                if !self.match_tok(TokKind::Comma)? {
                    break;
                }
            }
        }
        self.expect(TokKind::RParen, "expected ')'")?;
        Ok(())
    }

    fn skip_function_type(&mut self) -> Result<(), CompileError> {
        if self.check(TokKind::Lt) {
            self.skip_optional_generic_type_params()?;
        }
        self.skip_type_list_in_parens()?;
        if self.match_tok(TokKind::ThinArrow)? {
            if self.check(TokKind::LParen) {
                self.skip_type_list_in_parens()?;
                if self.match_tok(TokKind::ThinArrow)? {
                    self.skip_type_annotation()?;
                }
            } else if self.match_tok(TokKind::Ellipsis)? {
                self.skip_type_annotation()?;
            } else {
                self.skip_type_annotation()?;
                self.match_tok(TokKind::Ellipsis)?;
            }
        }
        self.match_tok(TokKind::Question)?;
        Ok(())
    }

    // ========================================================================
    // AST Pretty Printer
    // ========================================================================

    /// Same as the C++ `static std::string Parser::dumpAst(const FuncBody&)`.
    pub fn dump_ast(chunk: &FuncBody) -> String {
        let mut out = String::new();
        out.push_str("Chunk ");
        out.push_str(&bytes_to_text(&chunk.debug_name));
        out.push_str(":\n");
        if let Some(body) = &chunk.body {
            dump_block(&mut out, body, 1);
        }
        out
    }
}

// ============================================================================
// AST Pretty Printer helpers (same output as clvm_parser.cpp's dump*)
// ============================================================================

fn bytes_to_text(bytes: &[u8]) -> Cow<'_, str> {
    match std::str::from_utf8(bytes) {
        Ok(text) => Cow::Borrowed(text),
        Err(_) => Cow::Owned(bytes.iter().map(|&b| char::from(b)).collect()),
    }
}

/// Formats a double exactly like `std::ostream << double` (defaultfloat,
/// precision 6): six significant digits, trailing zeros removed, scientific
/// notation when the decimal exponent is below -4 or at least 6.
fn format_cpp_double(v: f64) -> String {
    if v.is_nan() {
        return "nan".to_owned();
    }
    if v.is_infinite() {
        return if v < 0.0 { "-inf" } else { "inf" }.to_owned();
    }
    if v == 0.0 {
        return if v.is_sign_negative() { "-0" } else { "0" }.to_owned();
    }

    // `{:.5e}` gives exactly six significant digits, correctly rounded.
    let sci = format!("{v:.5e}");
    let (mantissa, exponent) = sci
        .split_once('e')
        .expect("Rust scientific formatting always contains 'e'");
    let exponent: i32 = exponent.parse().expect("Rust prints a decimal exponent");
    let negative = mantissa.starts_with('-');
    let mut digits: String = mantissa.chars().filter(char::is_ascii_digit).collect();
    while digits.len() > 1 && digits.ends_with('0') {
        digits.pop();
    }

    let mut out = String::new();
    if negative {
        out.push('-');
    }

    if !(-4..6).contains(&exponent) {
        out.push_str(&digits[..1]);
        if digits.len() > 1 {
            out.push('.');
            out.push_str(&digits[1..]);
        }
        out.push('e');
        out.push(if exponent < 0 { '-' } else { '+' });
        let abs_exp = exponent.abs();
        if abs_exp < 10 {
            out.push('0');
        }
        out.push_str(&abs_exp.to_string());
        return out;
    }

    let int_len = exponent + 1;
    if int_len <= 0 {
        out.push_str("0.");
        for _ in 0..-int_len {
            out.push('0');
        }
        out.push_str(&digits);
    } else {
        let int_len = int_len as usize;
        if digits.len() <= int_len {
            out.push_str(&digits);
            for _ in digits.len()..int_len {
                out.push('0');
            }
        } else {
            out.push_str(&digits[..int_len]);
            out.push('.');
            out.push_str(&digits[int_len..]);
        }
    }
    out
}

fn dump_indent(out: &mut String, indent: usize) {
    for _ in 0..indent {
        out.push_str("  ");
    }
}

fn dump_expr_opt(out: &mut String, e: Option<&Expr>, indent: usize) {
    match e {
        Some(e) => dump_expr(out, e, indent),
        None => out.push_str("<null>"),
    }
}

fn dump_expr(out: &mut String, e: &Expr, indent: usize) {
    match e.kind {
        ExprKind::Nil => out.push_str("Nil"),
        ExprKind::Bool => out.push_str(if e.bool_val { "True" } else { "False" }),
        ExprKind::Number => {
            out.push_str("Num(");
            out.push_str(&format_cpp_double(e.num_val));
            out.push(')');
        }
        ExprKind::String => {
            out.push_str("Str(\"");
            out.push_str(&bytes_to_text(&e.str_val));
            out.push_str("\")");
        }
        ExprKind::Vararg => out.push_str("Vararg(...)"),
        ExprKind::Ident => {
            out.push_str("Ident(");
            out.push_str(&bytes_to_text(&e.name));
            out.push(')');
        }
        ExprKind::Unary => {
            out.push_str("Unary(");
            out.push_str(&(e.un_op as u8).to_string());
            out.push_str(", ");
            dump_expr_opt(out, e.lhs.as_deref(), indent);
            out.push(')');
        }
        ExprKind::Binary => {
            out.push_str("Binary(");
            out.push_str(&(e.bin_op as u8).to_string());
            out.push_str(", ");
            dump_expr_opt(out, e.lhs.as_deref(), indent);
            out.push_str(", ");
            dump_expr_opt(out, e.rhs.as_deref(), indent);
            out.push(')');
        }
        ExprKind::IfExpr => {
            out.push_str("IfExpr(");
            dump_expr_opt(out, e.cond_expr.as_deref(), indent);
            out.push_str(" then ");
            dump_expr_opt(out, e.then_expr.as_deref(), indent);
            out.push_str(" else ");
            dump_expr_opt(out, e.else_expr.as_deref(), indent);
            out.push(')');
        }
        ExprKind::InterpString => {
            out.push_str("Interp(");
            out.push_str(&e.interp_exprs.len().to_string());
            out.push_str(" parts)");
        }
        ExprKind::TableCtor => {
            out.push_str("Table(");
            out.push_str(&e.table_fields.len().to_string());
            out.push_str(" fields)");
        }
        ExprKind::FunctionExpr => {
            out.push_str("FuncExpr(");
            out.push_str(
                &e.func_body
                    .as_ref()
                    .map_or(0, |f| f.params.len())
                    .to_string(),
            );
            out.push_str(" params)");
        }
        ExprKind::Index => {
            dump_expr_opt(out, e.base_expr.as_deref(), indent);
            out.push('[');
            dump_expr_opt(out, e.index_expr.as_deref(), indent);
            out.push(']');
        }
        ExprKind::Field => {
            dump_expr_opt(out, e.base_expr.as_deref(), indent);
            out.push('.');
            out.push_str(&bytes_to_text(&e.member_name));
        }
        ExprKind::Call => {
            out.push_str("Call(");
            dump_expr_opt(out, e.base_expr.as_deref(), indent);
            out.push_str(", argc=");
            out.push_str(&e.call_args.len().to_string());
            out.push(')');
        }
        ExprKind::MethodCall => {
            out.push_str("MethodCall(");
            dump_expr_opt(out, e.base_expr.as_deref(), indent);
            out.push(':');
            out.push_str(&bytes_to_text(&e.member_name));
            out.push_str(", argc=");
            out.push_str(&e.call_args.len().to_string());
            out.push(')');
        }
        ExprKind::TypeAssertion => dump_expr_opt(out, e.lhs.as_deref(), indent),
        ExprKind::Paren => {
            out.push('(');
            dump_expr_opt(out, e.lhs.as_deref(), indent);
            out.push(')');
        }
    }
}

fn dump_stmt(out: &mut String, s: &Stmt, indent: usize) {
    dump_indent(out, indent);
    match s.kind {
        StmtKind::LocalDecl => {
            out.push_str("LocalDecl [");
            for (i, v) in s.vars.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                out.push_str(&bytes_to_text(&v.name));
            }
            out.push_str("]\n");
        }
        StmtKind::LocalFunc => {
            out.push_str("LocalFunc ");
            out.push_str(&bytes_to_text(&s.local_func_var.name));
            out.push('\n');
            if let Some(func) = &s.func_body {
                if let Some(body) = &func.body {
                    dump_block(out, body, indent + 1);
                }
            }
        }
        StmtKind::FuncDecl => {
            out.push_str("FuncDecl ");
            if let Some(func) = &s.func_body {
                out.push_str(&bytes_to_text(&func.debug_name));
            }
            out.push('\n');
            if let Some(func) = &s.func_body {
                if let Some(body) = &func.body {
                    dump_block(out, body, indent + 1);
                }
            }
        }
        StmtKind::Assign => {
            out.push_str("Assign (targets=");
            out.push_str(&s.targets.len().to_string());
            out.push_str(", vals=");
            out.push_str(&s.init_exprs.len().to_string());
            out.push_str(")\n");
        }
        StmtKind::CompoundAssign => {
            out.push_str("CompoundAssign(");
            dump_expr_opt(out, s.compound_target.as_deref(), indent);
            out.push_str(", ");
            dump_expr_opt(out, s.compound_value.as_deref(), indent);
            out.push_str(")\n");
        }
        StmtKind::ExprStmt => {
            out.push_str("ExprStmt: ");
            dump_expr_opt(out, s.call_expr.as_deref(), indent);
            out.push('\n');
        }
        StmtKind::IfStmt => {
            out.push_str("If ");
            dump_expr_opt(out, s.condition.as_deref(), indent);
            out.push('\n');
            if let Some(block) = &s.then_block {
                dump_block(out, block, indent + 1);
            }
            for branch in &s.else_if_branches {
                dump_indent(out, indent);
                out.push_str("ElseIf ");
                dump_expr_opt(out, branch.condition.as_deref(), indent);
                out.push('\n');
                if let Some(block) = &branch.then_block {
                    dump_block(out, block, indent + 1);
                }
            }
            if let Some(block) = &s.else_block {
                dump_indent(out, indent);
                out.push_str("Else\n");
                dump_block(out, block, indent + 1);
            }
        }
        StmtKind::WhileStmt => {
            out.push_str("While ");
            dump_expr_opt(out, s.condition.as_deref(), indent);
            out.push('\n');
            if let Some(block) = &s.loop_body {
                dump_block(out, block, indent + 1);
            }
        }
        StmtKind::RepeatStmt => {
            out.push_str("Repeat\n");
            if let Some(block) = &s.loop_body {
                dump_block(out, block, indent + 1);
            }
            dump_indent(out, indent);
            out.push_str("Until ");
            dump_expr_opt(out, s.condition.as_deref(), indent);
            out.push('\n');
        }
        StmtKind::NumericFor => {
            out.push_str("NumericFor ");
            out.push_str(&bytes_to_text(&s.num_for_var.name));
            out.push('\n');
            if let Some(block) = &s.loop_body {
                dump_block(out, block, indent + 1);
            }
        }
        StmtKind::GenericFor => {
            out.push_str("GenericFor (");
            out.push_str(&s.vars.len().to_string());
            out.push_str(" vars)\n");
            if let Some(block) = &s.loop_body {
                dump_block(out, block, indent + 1);
            }
        }
        StmtKind::DoBlock => {
            out.push_str("Do\n");
            if let Some(block) = &s.loop_body {
                dump_block(out, block, indent + 1);
            }
        }
        StmtKind::BreakStmt => out.push_str("Break\n"),
        StmtKind::ContinueStmt => out.push_str("Continue\n"),
        StmtKind::ReturnStmt => {
            out.push_str("Return (");
            out.push_str(&s.return_values.len().to_string());
            out.push_str(" vals)\n");
        }
        StmtKind::TypeDecl => {
            out.push_str(if s.is_exported_type {
                "ExportType "
            } else {
                "Type "
            });
            out.push_str(&bytes_to_text(&s.type_alias_name));
            out.push('\n');
        }
    }
}

fn dump_block(out: &mut String, b: &Block, indent: usize) {
    for st in &b.stmts {
        dump_stmt(out, st, indent);
    }
}
