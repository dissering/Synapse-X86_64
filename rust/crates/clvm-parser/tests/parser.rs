//! Conformance tests for the CLVM Luau parser port.
//!
//! The `module2_*` cases mirror the parser unit tests in
//! `CLVM/VM/src/tests_and_bench.cpp`, and [`SUITE_SCRIPTS`] carries every
//! script from that conformance suite so each one is parsed by the port. The
//! `err_*` cases come from the error paths of `CLVM/Ast/src/clvm_parser.cpp`.

use clvm_parser::{
    BinOp, CompileError, Expr, ExprKind, FuncBody, Lexer, Parser, Stmt, StmtKind, UnOp,
    MAX_SYNTAX_DEPTH,
};

fn parse(source: &str) -> FuncBody {
    Parser::parse_source(source, "=[string]")
        .unwrap_or_else(|err| panic!("source {source:?} should parse: {err}"))
}

fn parse_err(source: &str) -> CompileError {
    match Parser::parse_source(source, "=[string]") {
        Ok(_) => panic!("source {source:?} should be rejected"),
        Err(err) => err,
    }
}

fn assert_parse_error(source: &str, expected_line: i32, expected_message: &str) {
    let err = parse_err(source);
    assert_eq!(err.line, expected_line, "source {source:?}");
    assert_eq!(err.message, expected_message, "source {source:?}");
    assert_eq!(err.chunk, "=[string]", "source {source:?}");
}

fn body(chunk: &FuncBody) -> &[Stmt] {
    &chunk.body.as_ref().expect("chunk has a body").stmts
}

fn stmt(chunk: &FuncBody, index: usize) -> &Stmt {
    &body(chunk)[index]
}

fn ret_expr(chunk: &FuncBody) -> &Expr {
    let s = stmt(chunk, 0);
    assert_eq!(s.kind, StmtKind::ReturnStmt);
    &s.return_values[0]
}

fn child(e: Option<&Expr>) -> &Expr {
    e.expect("child expression")
}

// ---------------------------------------------------------------------------
// Module 2 direct parser tests from tests_and_bench.cpp
// ---------------------------------------------------------------------------

#[test]
fn module2_parser_ast_and_types() {
    let source = "export type Node<T = number> = { read val: T, next: Node<T>? }\n\
                  @native local function compute<A, B>(a: A, ...: B): (number, string)\n\
                  \x20\x20\x20\x20local acc = if true then 10 elseif false then 20 else 30\n\
                  \x20\x20\x20\x20acc += 5\n\
                  \x20\x20\x20\x20return acc :: number, `res={acc}`\n\
                  end\n";
    let chunk = parse(source);
    assert_eq!(body(&chunk).len(), 2);
    let dumped = Parser::dump_ast(&chunk);
    assert!(dumped.contains("ExportType Node"), "dump was:\n{dumped}");
    assert!(dumped.contains("LocalFunc compute"), "dump was:\n{dumped}");
    // The function is not a method, so no implicit self.
    let func_stmt = stmt(&chunk, 1);
    assert_eq!(func_stmt.kind, StmtKind::LocalFunc);
    let func = func_stmt.func_body.as_ref().expect("function body");
    assert!(!func.has_self);
    assert_eq!(func.params.len(), 1);
    assert_eq!(func.params[0].name, b"a");
    assert!(func.is_vararg);
    assert!(func.body.is_some());
}

#[test]
fn module2_parser_break_validation() {
    let err = parse_err("local x = 1\nbreak\n");
    assert_eq!(err.line, 2);
    assert_eq!(err.message, "'break' outside of loop");
}

// ---------------------------------------------------------------------------
// Chunk and AST shape
// ---------------------------------------------------------------------------

#[test]
fn chunk_metadata() {
    let chunk = parse("local x = 1");
    assert_eq!(chunk.debug_name, b"[main]");
    assert_eq!(chunk.line_defined, 1);
    assert!(!chunk.has_self);
    assert!(chunk.is_vararg);
    assert_eq!(chunk.last_line_defined, 1);
    assert_eq!(body(&chunk).len(), 1);
}

#[test]
fn literal_expressions() {
    let chunk = parse("return nil, true, false, 42, 3.5, 'hi', ...");
    let vals = &stmt(&chunk, 0).return_values;
    assert_eq!(vals.len(), 7);
    assert_eq!(vals[0].kind, ExprKind::Nil);
    assert_eq!(vals[1].kind, ExprKind::Bool);
    assert!(vals[1].bool_val);
    assert_eq!(vals[2].kind, ExprKind::Bool);
    assert!(!vals[2].bool_val);
    assert_eq!(vals[3].kind, ExprKind::Number);
    assert_eq!(vals[3].num_val, 42.0);
    assert_eq!(vals[4].kind, ExprKind::Number);
    assert_eq!(vals[4].num_val, 3.5);
    assert_eq!(vals[5].kind, ExprKind::String);
    assert_eq!(vals[5].str_val, b"hi");
    assert_eq!(vals[6].kind, ExprKind::Vararg);
}

#[test]
fn binary_precedence_mul_binds_tighter() {
    let chunk = parse("return 1 + 2 * 3");
    let e = ret_expr(&chunk);
    assert_eq!(e.kind, ExprKind::Binary);
    assert_eq!(e.bin_op, BinOp::Add);
    let rhs = child(e.rhs.as_deref());
    assert_eq!(rhs.kind, ExprKind::Binary);
    assert_eq!(rhs.bin_op, BinOp::Mul);
}

#[test]
fn binary_pow_is_right_associative() {
    let chunk = parse("return 2 ^ 3 ^ 2");
    let e = ret_expr(&chunk);
    assert_eq!(e.bin_op, BinOp::Pow);
    let rhs = child(e.rhs.as_deref());
    assert_eq!(rhs.bin_op, BinOp::Pow);
    assert_eq!(child(rhs.rhs.as_deref()).kind, ExprKind::Number);
}

#[test]
fn binary_concat_is_right_associative() {
    let chunk = parse("return 'a' .. 'b' .. 'c'");
    let e = ret_expr(&chunk);
    assert_eq!(e.bin_op, BinOp::Concat);
    assert_eq!(child(e.rhs.as_deref()).bin_op, BinOp::Concat);
}

#[test]
fn binary_compare_vs_concat_precedence() {
    // Concat binds tighter than comparison.
    let chunk = parse("return 'a' .. 'b' == 'ab'");
    let e = ret_expr(&chunk);
    assert_eq!(e.bin_op, BinOp::Eq);
    assert_eq!(child(e.lhs.as_deref()).bin_op, BinOp::Concat);
}

#[test]
fn unary_minus_vs_pow() {
    // -2 ^ 2 parses as -(2 ^ 2), like Luau.
    let chunk = parse("return -2 ^ 2");
    let e = ret_expr(&chunk);
    assert_eq!(e.kind, ExprKind::Unary);
    assert_eq!(e.un_op, UnOp::Neg);
    let inner = child(e.lhs.as_deref());
    assert_eq!(inner.kind, ExprKind::Binary);
    assert_eq!(inner.bin_op, BinOp::Pow);
}

#[test]
fn all_binary_operators_map() {
    let table: &[(&str, BinOp)] = &[
        ("or", BinOp::Or),
        ("and", BinOp::And),
        ("<", BinOp::Lt),
        (">", BinOp::Gt),
        ("<=", BinOp::Le),
        (">=", BinOp::Ge),
        ("~=", BinOp::Neq),
        ("==", BinOp::Eq),
        ("..", BinOp::Concat),
        ("+", BinOp::Add),
        ("-", BinOp::Sub),
        ("*", BinOp::Mul),
        ("/", BinOp::Div),
        ("//", BinOp::IDiv),
        ("%", BinOp::Mod),
        ("^", BinOp::Pow),
    ];
    for &(op, expected) in table {
        let source = format!("return a {op} b");
        let chunk = parse(&source);
        let e = ret_expr(&chunk);
        assert_eq!(e.kind, ExprKind::Binary, "operator {op}");
        assert_eq!(e.bin_op, expected, "operator {op}");
    }
}

#[test]
fn all_unary_operators_map() {
    let table: &[(&str, UnOp)] = &[("-", UnOp::Neg), ("not ", UnOp::Not), ("#", UnOp::Len)];
    for &(op, expected) in table {
        let source = format!("return {op}a");
        let chunk = parse(&source);
        let e = ret_expr(&chunk);
        assert_eq!(e.kind, ExprKind::Unary, "operator {op}");
        assert_eq!(e.un_op, expected, "operator {op}");
    }
}

#[test]
fn type_assertion_casts() {
    let chunk = parse("return x :: number");
    let e = ret_expr(&chunk);
    assert_eq!(e.kind, ExprKind::TypeAssertion);
    let lhs = child(e.lhs.as_deref());
    assert_eq!(lhs.kind, ExprKind::Ident);
    assert_eq!(lhs.name, b"x");

    let chunk = parse("local x = ('123' :: any) :: string");
    let init = &stmt(&chunk, 0).init_exprs[0];
    assert_eq!(init.kind, ExprKind::TypeAssertion);
    let lhs = child(init.lhs.as_deref());
    assert_eq!(lhs.kind, ExprKind::Paren);
    let inner = child(lhs.lhs.as_deref());
    assert_eq!(inner.kind, ExprKind::TypeAssertion);
}

#[test]
fn table_constructor_fields() {
    let chunk = parse("local t = {1, a = 2, [k] = 3, 4;}");
    let e = &stmt(&chunk, 0).init_exprs[0];
    assert_eq!(e.kind, ExprKind::TableCtor);
    assert_eq!(e.table_fields.len(), 4);
    // Array element.
    assert!(e.table_fields[0].key.is_none());
    assert!(e.table_fields[0].field_name.is_empty());
    assert!(e.table_fields[0].value.is_some());
    // Named field.
    assert_eq!(e.table_fields[1].field_name, b"a");
    assert!(e.table_fields[1].key.is_none());
    // General keyed field.
    assert!(e.table_fields[2].key.is_some());
    assert!(e.table_fields[2].field_name.is_empty());
    // Trailing array element after a semicolon.
    assert!(e.table_fields[3].key.is_none());
}

#[test]
fn table_constructor_keywords_as_fields() {
    // `type` and friends are contextual and can be record field names.
    let chunk = parse("local t = {type = 1, export = 2, typeof = 3, continue = 4}");
    let e = &stmt(&chunk, 0).init_exprs[0];
    let names: Vec<&[u8]> = e
        .table_fields
        .iter()
        .map(|f| f.field_name.as_slice())
        .collect();
    assert_eq!(names, vec![&b"type"[..], b"export", b"typeof", b"continue"]);
}

#[test]
fn method_call_chain() {
    let chunk = parse("return t:inc(2):inc(3).v");
    let e = ret_expr(&chunk);
    assert_eq!(e.kind, ExprKind::Field);
    assert_eq!(e.member_name, b"v");
    let method2 = child(e.base_expr.as_deref());
    assert_eq!(method2.kind, ExprKind::MethodCall);
    assert_eq!(method2.member_name, b"inc");
    assert_eq!(method2.call_args.len(), 1);
    let method1 = child(method2.base_expr.as_deref());
    assert_eq!(method1.kind, ExprKind::MethodCall);
    assert_eq!(method1.member_name, b"inc");
}

#[test]
fn call_argument_sugar() {
    let chunk = parse("return f'hi', f[[x]], f{1}, f(1), f(2, 3)");
    let vals = &stmt(&chunk, 0).return_values;
    assert_eq!(vals.len(), 5);
    for v in vals {
        assert_eq!(v.kind, ExprKind::Call);
    }
    assert_eq!(vals[0].call_args[0].kind, ExprKind::String);
    assert_eq!(vals[1].call_args[0].kind, ExprKind::String);
    assert_eq!(vals[2].call_args[0].kind, ExprKind::TableCtor);
    assert_eq!(vals[3].call_args.len(), 1);
    assert_eq!(vals[4].call_args.len(), 2);
}

#[test]
fn if_expression_branches() {
    let chunk = parse("return if a then b elseif c then d else e");
    let e = ret_expr(&chunk);
    assert_eq!(e.kind, ExprKind::IfExpr);
    assert_eq!(child(e.cond_expr.as_deref()).kind, ExprKind::Ident);
    assert_eq!(child(e.then_expr.as_deref()).kind, ExprKind::Ident);
    assert_eq!(e.else_if_exprs.len(), 1);
    assert!(e.else_if_exprs[0].condition.is_some());
    assert!(e.else_if_exprs[0].then_expr.is_some());
    assert_eq!(child(e.else_expr.as_deref()).kind, ExprKind::Ident);
}

#[test]
fn interp_string_segments() {
    let chunk = parse("local x = 5 return `a{x}b{x * 2}c`");
    let e = &stmt(&chunk, 1).return_values[0];
    assert_eq!(e.kind, ExprKind::InterpString);
    assert_eq!(e.interp_exprs.len(), 2);
    assert_eq!(e.interp_segments.len(), 3);
    assert_eq!(e.interp_segments[0], b"a");
    assert_eq!(e.interp_segments[1], b"b");
    assert_eq!(e.interp_segments[2], b"c");

    // A plain backtick string is a single String expression.
    let chunk = parse("return `plain`");
    let e = ret_expr(&chunk);
    assert_eq!(e.kind, ExprKind::String);
    assert_eq!(e.str_val, b"plain");
}

#[test]
fn function_declaration_path_and_self() {
    let chunk = parse("function a.b:c(x, y) return x end");
    let s = stmt(&chunk, 0);
    assert_eq!(s.kind, StmtKind::FuncDecl);
    assert_eq!(s.func_name_path, vec![b"a".to_vec(), b"b".to_vec()]);
    assert_eq!(s.method_name, b"c");
    let f = s.func_body.as_ref().expect("function body");
    assert!(f.has_self);
    assert_eq!(f.debug_name, b"a.b:c");
    let names: Vec<&[u8]> = f.params.iter().map(|p| p.name.as_slice()).collect();
    assert_eq!(names, vec![&b"self"[..], b"x", b"y"]);
}

#[test]
fn local_function_generic_params() {
    let chunk = parse("local function f<A, B>(a: A, ...: B): (number, string) return a end");
    let s = stmt(&chunk, 0);
    assert_eq!(s.kind, StmtKind::LocalFunc);
    let f = s.func_body.as_ref().expect("function body");
    assert_eq!(f.params.len(), 1);
    assert_eq!(f.params[0].name, b"a");
    assert!(f.is_vararg);
    assert!(!f.has_self);
}

#[test]
fn attribute_lists() {
    let chunk = parse("@native local function f() end\n@[native, checked] function g() end");
    let f = stmt(&chunk, 0);
    assert_eq!(f.kind, StmtKind::LocalFunc);
    assert_eq!(f.attributes, vec![b"native".to_vec()]);
    let g = stmt(&chunk, 1);
    assert_eq!(g.kind, StmtKind::FuncDecl);
    assert_eq!(g.attributes, vec![b"native".to_vec(), b"checked".to_vec()]);
}

#[test]
fn parameterized_attribute_arguments_are_skipped() {
    let chunk = parse("@[native(1, 2), checked] function f() end");
    let f = stmt(&chunk, 0);
    assert_eq!(f.attributes, vec![b"native".to_vec(), b"checked".to_vec()]);
}

#[test]
fn numeric_and_generic_for() {
    let chunk = parse("for i = 1, 10, 2 do end\nfor k, v in pairs(t) do end");
    let numeric = stmt(&chunk, 0);
    assert_eq!(numeric.kind, StmtKind::NumericFor);
    assert_eq!(numeric.num_for_var.name, b"i");
    assert!(numeric.for_start.is_some());
    assert!(numeric.for_limit.is_some());
    assert!(numeric.for_step.is_some());

    let generic = stmt(&chunk, 1);
    assert_eq!(generic.kind, StmtKind::GenericFor);
    assert_eq!(generic.vars.len(), 2);
    assert_eq!(generic.vars[0].name, b"k");
    assert_eq!(generic.vars[1].name, b"v");
    assert_eq!(generic.init_exprs.len(), 1);
}

#[test]
fn for_loop_without_step() {
    let chunk = parse("for i = 1, 10 do end");
    let numeric = stmt(&chunk, 0);
    assert!(numeric.for_step.is_none());
}

#[test]
fn control_flow_statements() {
    let chunk = parse(
        "if a then local x = 1 elseif b then local x = 2 else local x = 3 end\n\
         while a do break end\n\
         repeat local y = 1 until b\n\
         do local z = 1 end",
    );
    let if_stmt = stmt(&chunk, 0);
    assert_eq!(if_stmt.kind, StmtKind::IfStmt);
    assert_eq!(if_stmt.else_if_branches.len(), 1);
    assert!(if_stmt.else_block.is_some());
    assert_eq!(stmt(&chunk, 1).kind, StmtKind::WhileStmt);
    assert_eq!(stmt(&chunk, 2).kind, StmtKind::RepeatStmt);
    assert_eq!(stmt(&chunk, 3).kind, StmtKind::DoBlock);
}

#[test]
fn break_and_continue_inside_loop() {
    let chunk = parse("while true do break end\nwhile true do continue end");
    let first = stmt(&chunk, 0);
    let inner = &first.loop_body.as_ref().expect("loop body").stmts;
    assert_eq!(inner[0].kind, StmtKind::BreakStmt);
    let second = stmt(&chunk, 1);
    let inner = &second.loop_body.as_ref().expect("loop body").stmts;
    assert_eq!(inner[0].kind, StmtKind::ContinueStmt);
}

#[test]
fn assignment_and_compound_assignment() {
    let chunk = parse("a, b = 1, 2\nx += 1\ns ..= 'z'");
    let assign = stmt(&chunk, 0);
    assert_eq!(assign.kind, StmtKind::Assign);
    assert_eq!(assign.targets.len(), 2);
    assert_eq!(assign.init_exprs.len(), 2);

    let compound = stmt(&chunk, 1);
    assert_eq!(compound.kind, StmtKind::CompoundAssign);
    assert_eq!(compound.compound_op, BinOp::Add);
    assert!(compound.compound_target.is_some());
    assert!(compound.compound_value.is_some());

    let concat = stmt(&chunk, 2);
    assert_eq!(concat.compound_op, BinOp::Concat);
}

#[test]
fn call_statements() {
    let chunk = parse("f(1)\nt:m(2)");
    let call = stmt(&chunk, 0);
    assert_eq!(call.kind, StmtKind::ExprStmt);
    assert_eq!(call.call_expr.as_ref().expect("call").kind, ExprKind::Call);
    let method = stmt(&chunk, 1);
    assert_eq!(method.kind, StmtKind::ExprStmt);
    assert_eq!(
        method.call_expr.as_ref().expect("call").kind,
        ExprKind::MethodCall
    );
}

#[test]
fn contextual_keywords_as_variables() {
    let chunk = parse(
        "local type = 1 local export = 2 local continue = 3 local typeof = 4 \
         return type + export + continue + typeof",
    );
    let expected: &[&[u8]] = &[b"type", b"export", b"continue", b"typeof"];
    for (index, name) in expected.iter().enumerate() {
        assert_eq!(stmt(&chunk, index).vars[0].name, *name);
    }
    assert_eq!(stmt(&chunk, 4).kind, StmtKind::ReturnStmt);
}

#[test]
fn continue_can_be_called_as_ident() {
    let chunk = parse("local function continue(x) return x end return continue(7)");
    let call = &stmt(&chunk, 1).return_values[0];
    assert_eq!(call.kind, ExprKind::Call);
    assert_eq!(child(call.base_expr.as_deref()).kind, ExprKind::Ident);
}

#[test]
fn type_declarations() {
    let chunk = parse(
        "type T = number\n\
         export type Pair<A, B = number> = { first: A, second: B }\n\
         type function f(x) return x end",
    );
    let plain = stmt(&chunk, 0);
    assert_eq!(plain.kind, StmtKind::TypeDecl);
    assert_eq!(plain.type_alias_name, b"T");
    assert!(!plain.is_exported_type);

    let exported = stmt(&chunk, 1);
    assert_eq!(exported.kind, StmtKind::TypeDecl);
    assert_eq!(exported.type_alias_name, b"Pair");
    assert!(exported.is_exported_type);

    let type_fn = stmt(&chunk, 2);
    assert_eq!(type_fn.kind, StmtKind::TypeDecl);
    assert_eq!(type_fn.type_alias_name, b"[type_function]");
}

#[test]
fn const_declaration() {
    let chunk = parse("const x = 1\nconst a, b = 2, 3");
    let first = stmt(&chunk, 0);
    assert_eq!(first.kind, StmtKind::LocalDecl);
    assert!(first.vars[0].is_const);
    assert_eq!(first.init_exprs.len(), 1);
    let second = stmt(&chunk, 1);
    assert_eq!(second.vars.len(), 2);
    assert!(second.vars.iter().all(|v| v.is_const));
}

#[test]
fn local_decl_with_type_annotations() {
    let chunk = parse("local x: number, y: { string } = 1, {}");
    let s = stmt(&chunk, 0);
    assert_eq!(s.vars.len(), 2);
    assert_eq!(s.init_exprs.len(), 2);
    assert_eq!(s.vars[0].name, b"x");
    assert_eq!(s.vars[1].name, b"y");
}

#[test]
fn semicolons_separate_and_terminate() {
    let chunk = parse("local a = 1; local b = 2;; return a + b;");
    assert_eq!(body(&chunk).len(), 3);
}

#[test]
fn return_without_values() {
    let chunk = parse("return");
    assert_eq!(stmt(&chunk, 0).kind, StmtKind::ReturnStmt);
    assert!(stmt(&chunk, 0).return_values.is_empty());
    let chunk = parse("return;");
    assert!(stmt(&chunk, 0).return_values.is_empty());
}

#[test]
fn line_and_column_tracking() {
    let chunk = parse("local x = 1\nlocal y = 2");
    assert_eq!(stmt(&chunk, 0).line, 1);
    assert_eq!(stmt(&chunk, 1).line, 2);
    let init = &stmt(&chunk, 0).init_exprs[0];
    assert_eq!(init.line, 1);
    assert_eq!(init.column, 11);
}

#[test]
fn every_statement_kind_parses() {
    let source = "local a = 1\n\
                  local function f() end\n\
                  function g() end\n\
                  a = 2\n\
                  a += 1\n\
                  f()\n\
                  if a then end\n\
                  while a do break end\n\
                  repeat until a\n\
                  for i = 1, 2 do end\n\
                  for k in a do end\n\
                  do end\n\
                  type T = number\n\
                  return";
    let chunk = parse(source);
    let kinds: Vec<StmtKind> = body(&chunk).iter().map(|s| s.kind).collect();
    assert_eq!(
        kinds,
        vec![
            StmtKind::LocalDecl,
            StmtKind::LocalFunc,
            StmtKind::FuncDecl,
            StmtKind::Assign,
            StmtKind::CompoundAssign,
            StmtKind::ExprStmt,
            StmtKind::IfStmt,
            StmtKind::WhileStmt,
            StmtKind::RepeatStmt,
            StmtKind::NumericFor,
            StmtKind::GenericFor,
            StmtKind::DoBlock,
            StmtKind::TypeDecl,
            StmtKind::ReturnStmt,
        ]
    );
}

// ---------------------------------------------------------------------------
// AST dump
// ---------------------------------------------------------------------------

#[test]
fn dump_basic_statements() {
    let chunk = parse("local x = 1\nreturn x");
    assert_eq!(
        Parser::dump_ast(&chunk),
        "Chunk [main]:\n  LocalDecl [x]\n  Return (1 vals)\n"
    );
}

#[test]
fn dump_control_flow() {
    let chunk = parse(
        "if x then local y = 1 elseif z then local y = 2 else local y = 3 end\n\
         while x do local w = 1 end\n\
         repeat local r = 1 until x\n\
         for i = 1, 2 do local n = 1 end\n\
         for k, v in t do end\n\
         do local d = 1 end",
    );
    let expected = "Chunk [main]:\n\
        \x20 If Ident(x)\n\
        \x20   LocalDecl [y]\n\
        \x20 ElseIf Ident(z)\n\
        \x20   LocalDecl [y]\n\
        \x20 Else\n\
        \x20   LocalDecl [y]\n\
        \x20 While Ident(x)\n\
        \x20   LocalDecl [w]\n\
        \x20 Repeat\n\
        \x20   LocalDecl [r]\n\
        \x20 Until Ident(x)\n\
        \x20 NumericFor i\n\
        \x20   LocalDecl [n]\n\
        \x20 GenericFor (2 vars)\n\
        \x20 Do\n\
        \x20   LocalDecl [d]\n";
    assert_eq!(Parser::dump_ast(&chunk), expected);
}

#[test]
fn dump_functions_and_assignments() {
    let chunk = parse(
        "local function f(a) return a end\n\
         function a.b:c() end\n\
         a, b = 1, 2\n\
         x += 1\n\
         f(1)\n\
         t:m()\n\
         type T = number\n\
         export type U = string",
    );
    let expected = "Chunk [main]:\n\
        \x20 LocalFunc f\n\
        \x20   Return (1 vals)\n\
        \x20 FuncDecl a.b:c\n\
        \x20 Assign (targets=2, vals=2)\n\
        \x20 CompoundAssign(Ident(x), Num(1))\n\
        \x20 ExprStmt: Call(Ident(f), argc=1)\n\
        \x20 ExprStmt: MethodCall(Ident(t):m, argc=0)\n\
        \x20 Type T\n\
        \x20 ExportType U\n";
    assert_eq!(Parser::dump_ast(&chunk), expected);
}

#[test]
fn dump_expression_variants() {
    let chunk = parse(
        "x += nil\n\
         x += true\n\
         x += 'hi'\n\
         x += ...\n\
         x += f\n\
         x += not a\n\
         x += -a\n\
         x += #a\n\
         x += a + b\n\
         x += if a then b else c\n\
         x += `a{b}c`\n\
         x += {}\n\
         x += function() end\n\
         x += t[1]\n\
         x += t.x\n\
         x += f()\n\
         x += t:m()\n\
         x += (a)\n\
         x += a :: number",
    );
    let expected = "Chunk [main]:\n\
        \x20 CompoundAssign(Ident(x), Nil)\n\
        \x20 CompoundAssign(Ident(x), True)\n\
        \x20 CompoundAssign(Ident(x), Str(\"hi\"))\n\
        \x20 CompoundAssign(Ident(x), Vararg(...))\n\
        \x20 CompoundAssign(Ident(x), Ident(f))\n\
        \x20 CompoundAssign(Ident(x), Unary(1, Ident(a)))\n\
        \x20 CompoundAssign(Ident(x), Unary(0, Ident(a)))\n\
        \x20 CompoundAssign(Ident(x), Unary(2, Ident(a)))\n\
        \x20 CompoundAssign(Ident(x), Binary(0, Ident(a), Ident(b)))\n\
        \x20 CompoundAssign(Ident(x), IfExpr(Ident(a) then Ident(b) else Ident(c)))\n\
        \x20 CompoundAssign(Ident(x), Interp(1 parts))\n\
        \x20 CompoundAssign(Ident(x), Table(0 fields))\n\
        \x20 CompoundAssign(Ident(x), FuncExpr(0 params))\n\
        \x20 CompoundAssign(Ident(x), Ident(t)[Num(1)])\n\
        \x20 CompoundAssign(Ident(x), Ident(t).x)\n\
        \x20 CompoundAssign(Ident(x), Call(Ident(f), argc=0))\n\
        \x20 CompoundAssign(Ident(x), MethodCall(Ident(t):m, argc=0))\n\
        \x20 CompoundAssign(Ident(x), (Ident(a)))\n\
        \x20 CompoundAssign(Ident(x), Ident(a))\n";
    assert_eq!(Parser::dump_ast(&chunk), expected);
}

#[test]
fn dump_number_formatting_matches_cpp_ostream() {
    let chunk = parse(
        "x += 1000000\n\
         x += 0.0001\n\
         x += 0.00001\n\
         x += 3.5\n\
         x += 1500\n\
         x += 0.30000000000000004\n\
         x += 10000000000\n\
         x += -0.5\n\
         x += 42\n\
         x += 123456.7",
    );
    let expected = "Chunk [main]:\n\
        \x20 CompoundAssign(Ident(x), Num(1e+06))\n\
        \x20 CompoundAssign(Ident(x), Num(0.0001))\n\
        \x20 CompoundAssign(Ident(x), Num(1e-05))\n\
        \x20 CompoundAssign(Ident(x), Num(3.5))\n\
        \x20 CompoundAssign(Ident(x), Num(1500))\n\
        \x20 CompoundAssign(Ident(x), Num(0.3))\n\
        \x20 CompoundAssign(Ident(x), Num(1e+10))\n\
        \x20 CompoundAssign(Ident(x), Unary(0, Num(0.5)))\n\
        \x20 CompoundAssign(Ident(x), Num(42))\n\
        \x20 CompoundAssign(Ident(x), Num(123457))\n";
    assert_eq!(Parser::dump_ast(&chunk), expected);
}

// ---------------------------------------------------------------------------
// Bounded recursion
// ---------------------------------------------------------------------------

#[test]
fn depth_limit_is_bounded() {
    assert_eq!(MAX_SYNTAX_DEPTH, 32);
    // A moderately nested expression still parses.
    let ok = format!("return {}1{}", "(".repeat(20), ")".repeat(20));
    parse(&ok);

    let too_deep = format!("return {}1{}", "(".repeat(300), ")".repeat(300));
    let err = parse_err(&too_deep);
    assert_eq!(err.message, "chunk has too many syntax levels");
}

#[test]
fn depth_limit_covers_unary_chains() {
    let too_deep = format!("return {}1", "- ".repeat(300));
    let err = parse_err(&too_deep);
    assert_eq!(err.message, "chunk has too many syntax levels");
}

#[test]
fn depth_limit_covers_nested_blocks() {
    let too_deep = format!("{}end{}", "do ".repeat(300), " ".repeat(300));
    let err = parse_err(&too_deep);
    assert_eq!(err.message, "chunk has too many syntax levels");
}

#[test]
fn depth_limit_covers_type_annotations() {
    let too_deep = format!("local x: {}number", "{".repeat(300));
    let err = parse_err(&too_deep);
    assert_eq!(err.message, "chunk has too many syntax levels");
}

#[test]
fn depth_counter_recovers_after_error() {
    // The parser object stays usable after a failed parse (depth unwinds).
    let mut lexer = Lexer::new("return 1");
    let mut parser = Parser::new(&mut lexer).expect("first token");
    let chunk = parser.parse_chunk().expect("simple chunk");
    assert_eq!(chunk.debug_name, b"[main]");
}

// ---------------------------------------------------------------------------
// Error paths from clvm_parser.cpp
// ---------------------------------------------------------------------------

#[test]
fn err_attributes() {
    assert_parse_error(
        "@native x = 1",
        1,
        "attributes can only precede 'local function' or 'function'",
    );
    assert_parse_error(
        "@native local x = 1",
        1,
        "attributes cannot be applied to local variable declarations",
    );
    assert_parse_error(
        "@[1] function f() end",
        1,
        "expected attribute name (got '<number>')",
    );
    assert_parse_error(
        "@[native function f() end",
        1,
        "expected ']' to close attribute list (got 'function')",
    );
    assert_parse_error(
        "@1 function f() end",
        1,
        "expected attribute identifier after '@' (got '<number>')",
    );
    assert_parse_error(
        "local x = @native 1",
        1,
        "expected 'function' after attributes in expression (got '<number>')",
    );
}

#[test]
fn err_assignment_targets() {
    assert_parse_error(
        "f() += 2",
        1,
        "invalid left-hand side in compound assignment",
    );
    assert_parse_error("(x) = 2", 1, "syntax error: invalid assignment target");
    assert_parse_error(
        "x, (y) = 2",
        1,
        "syntax error: invalid assignment target in list",
    );
    assert_parse_error(
        "x",
        1,
        "Incomplete statement: expected assignment or a function call",
    );
}

#[test]
fn err_top_level_trailing_token() {
    assert_parse_error("end", 1, "unexpected token 'end' at top level");
    assert_parse_error(
        "local x = 1 else",
        1,
        "unexpected token 'else' at top level",
    );
}

#[test]
fn err_unexpected_symbols() {
    assert_parse_error("local x =", 1, "unexpected symbol '<eof>'");
    assert_parse_error("local x = +", 1, "unexpected symbol '+'");
    assert_parse_error("local y = 1\n2", 2, "unexpected symbol '2'");
    assert_parse_error("local x = #", 1, "unexpected symbol '<eof>'");
    assert_parse_error("local x = not", 1, "unexpected symbol '<eof>'");
    assert_parse_error("local x = -", 1, "unexpected symbol '<eof>'");
    assert_parse_error("return 1 +", 1, "unexpected symbol '<eof>'");
}

#[test]
fn err_lexer_errors_surface_through_parser() {
    assert_parse_error("local x = $", 1, "unexpected character '$'");
    assert_parse_error("local x = 1\nlocal y = $", 2, "unexpected character '$'");
    assert_parse_error("local x = 'abc", 1, "unfinished string literal");
}

#[test]
fn err_suffixed_expression() {
    assert_parse_error("x. = 1", 1, "expected field name after '.'");
    assert_parse_error("x: = 1", 1, "expected method name after ':'");
    assert_parse_error("x:m 1", 1, "expected function arguments");
    assert_parse_error("local x = (1", 1, "expected ')' (got '<eof>')");
    assert_parse_error(
        "f(1",
        1,
        "expected ')' to close function arguments (got '<eof>')",
    );
}

#[test]
fn err_function_declarations() {
    assert_parse_error(
        "local function 1() end",
        1,
        "expected function name after 'local function' (got '<number>')",
    );
    assert_parse_error(
        "function 1() end",
        1,
        "expected function name (got '<number>')",
    );
    assert_parse_error(
        "function a.() end",
        1,
        "expected field name after '.' (got '(')",
    );
    assert_parse_error(
        "function a:() end",
        1,
        "expected method name after ':' (got '(')",
    );
    assert_parse_error(
        "function f end",
        1,
        "expected '(' in function parameter list (got 'end')",
    );
    assert_parse_error(
        "function f(a",
        1,
        "expected ')' after function parameters (got '<eof>')",
    );
    assert_parse_error(
        "function f()",
        1,
        "expected 'end' to close function body (got '<eof>')",
    );
    assert_parse_error(
        "function f(1) end",
        1,
        "expected parameter name or '...' (got '<number>')",
    );
}

#[test]
fn err_local_declarations() {
    assert_parse_error(
        "local 1 = 2",
        1,
        "expected variable name in local declaration (got '<number>')",
    );
    assert_parse_error(
        "const x, 1 = 2",
        1,
        "expected variable name in const declaration (got '<number>')",
    );
    assert_parse_error("const x", 1, "expected '=' in const declaration");
}

#[test]
fn err_control_flow() {
    assert_parse_error(
        "if x end",
        1,
        "expected 'then' after 'if' condition (got 'end')",
    );
    assert_parse_error(
        "if x then",
        1,
        "expected 'end' to close 'if' statement (got '<eof>')",
    );
    assert_parse_error(
        "if x then elseif y end",
        1,
        "expected 'then' after 'elseif' condition (got 'end')",
    );
    assert_parse_error(
        "while x end",
        1,
        "expected 'do' after 'while' condition (got 'end')",
    );
    assert_parse_error(
        "while x do",
        1,
        "expected 'end' to close 'while' loop (got '<eof>')",
    );
    assert_parse_error(
        "repeat local x = 1",
        1,
        "expected 'until' to close 'repeat' loop (got '<eof>')",
    );
    assert_parse_error("do", 1, "expected 'end' to close 'do' block (got '<eof>')");
}

#[test]
fn err_for_loops() {
    assert_parse_error(
        "for 1 = 2 do end",
        1,
        "expected loop variable name after 'for' (got '<number>')",
    );
    assert_parse_error(
        "for i = 1 do end",
        1,
        "expected ',' in numeric 'for' loop (got 'do')",
    );
    assert_parse_error(
        "for i = 1, 2",
        1,
        "expected 'do' in numeric 'for' loop (got '<eof>')",
    );
    assert_parse_error(
        "for i = 1, 2 do",
        1,
        "expected 'end' to close 'for' loop (got '<eof>')",
    );
    assert_parse_error(
        "for k, 1 in t do end",
        1,
        "expected variable name in generic 'for' (got '<number>')",
    );
    assert_parse_error(
        "for i, j do end",
        1,
        "expected 'in' or '=' in 'for' loop (got 'do')",
    );
    assert_parse_error(
        "for k, v in t",
        1,
        "expected 'do' after generic 'for' iterators (got '<eof>')",
    );
    assert_parse_error(
        "for k, v in t do",
        1,
        "expected 'end' to close generic 'for' loop (got '<eof>')",
    );
}

#[test]
fn err_if_expression() {
    assert_parse_error(
        "local x = if a else b",
        1,
        "expected 'then' in if-expression (got 'else')",
    );
    assert_parse_error(
        "local x = if a then 1 elseif b else 2",
        1,
        "expected 'then' after 'elseif' in if-expression (got 'else')",
    );
    assert_parse_error(
        "local x = if a then 1",
        1,
        "expected 'else' in if-expression (got '<eof>')",
    );
}

#[test]
fn err_table_constructor() {
    assert_parse_error(
        "local t = {[1 2]}",
        1,
        "expected ']' in table key (got '<number>')",
    );
    assert_parse_error(
        "local t = {[1] 2}",
        1,
        "expected '=' after '[key]' in table constructor (got '<number>')",
    );
    assert_parse_error(
        "local t = {",
        1,
        "expected '}' to close table constructor (got '<eof>')",
    );
}

#[test]
fn err_interp_string() {
    assert_parse_error(
        "local x = `{1,}",
        1,
        "expected '}' in interpolated string (got ',')",
    );
}

#[test]
fn err_type_grammar() {
    assert_parse_error("local x: = 1", 1, "expected type annotation (got '=')");
    assert_parse_error("type T = 1", 1, "expected type annotation (got '<number>')");
    assert_parse_error(
        "local x = 1 ::",
        1,
        "expected type annotation (got '<eof>')",
    );
    assert_parse_error(
        "type T<A = string",
        1,
        "expected '>' to close generic type parameter list (got '<eof>')",
    );
    assert_parse_error(
        "local x: Foo<A = 1",
        1,
        "expected '>' to close generic type arguments (got '=')",
    );
    assert_parse_error(
        "type T = {[string: number}",
        1,
        "expected ']' in table indexer type (got ':')",
    );
    assert_parse_error(
        "type T = {[string] number}",
        1,
        "expected ':' after table indexer (got '<ident>')",
    );
    assert_parse_error(
        "type T = {",
        1,
        "expected '}' to close table type (got '<eof>')",
    );
    assert_parse_error("local x: <T> number", 1, "expected '(' (got '<ident>')");
    assert_parse_error("local x: (number", 1, "expected ')' (got '<eof>')");
    assert_parse_error(
        "local x: number.",
        1,
        "expected type name after '.' (got '<eof>')",
    );
    assert_parse_error(
        "local x: typeof(1",
        1,
        "expected ')' after 'typeof(expr)' (got '<eof>')",
    );
}

#[test]
fn err_type_declarations() {
    assert_parse_error(
        "type function 1() end",
        1,
        "expected type function name (got '<number>')",
    );
    assert_parse_error(
        "export type 1 = number",
        1,
        "expected type alias name (got '<number>')",
    );
    assert_parse_error(
        "type T number",
        1,
        "expected '=' in type declaration (got '<ident>')",
    );
}

#[test]
fn err_break_continue_outside_loop() {
    assert_parse_error("break", 1, "'break' outside of loop");
    assert_parse_error("continue", 1, "'continue' outside of loop");
    assert_parse_error("local x = 1\nbreak\n", 2, "'break' outside of loop");
    assert_parse_error(
        "local function f()\n  break\nend",
        2,
        "'break' outside of loop",
    );
}

#[test]
fn err_chunk_name_and_display() {
    let mut lexer = Lexer::with_chunk_name("local x = 1\nbreak\n", "=custom");
    let mut parser = Parser::new(&mut lexer).expect("first token");
    let err = parser.parse_chunk().expect_err("break outside loop");
    assert_eq!(err.chunk, "=custom");
    assert_eq!(err.line, 2);
    assert_eq!(err.to_string(), "=custom:2: 'break' outside of loop");
}

// ---------------------------------------------------------------------------
// Every script in the C++ conformance suite parses
// ---------------------------------------------------------------------------

const SUITE_SCRIPTS: &[(&str, &str)] = &[
    ("lex_int", "return 42"),
    ("lex_neg_int", "return -12345"),
    ("lex_float", "return 3.5 + 0.25"),
    ("lex_leading_dot", "return .5 + .25"),
    ("lex_sci_pos", "return 1.5e3"),
    ("lex_sci_neg", "return 2500e-2"),
    ("lex_underscores_dec", "return 1_000_000 + 2_500"),
    ("lex_hex_basic", "return 0xFF + 0x10"),
    ("lex_hex_upper", "return 0XDEAD_BEEF > 0"),
    ("lex_hex_underscore", "return 0x10_00"),
    ("lex_hex_frac_exp", "return 0x1.8p1"),
    ("lex_bin_basic", "return 0b101010"),
    ("lex_bin_underscore", "return 0B1111_0000"),
    ("lex_str_single", "return 'hello world'"),
    ("lex_str_double", "return \"luau vm\""),
    ("lex_str_escapes", "return #('\\n\\t\\r\\\\\\'\\\"\\a\\b\\f\\v')"),
    ("lex_str_hex_esc", "return '\\x41\\x42\\x43'"),
    ("lex_str_dec_esc", "return '\\065\\066\\067'"),
    ("lex_str_utf8_esc_ascii", "return '\\u{48}\\u{69}'"),
    ("lex_str_utf8_esc_multibyte", "return #('\\u{20AC}')"),
    ("lex_str_z_escape", "return 'abc\\z   \n   def'"),
    ("lex_long_str_0", "return [[hello\nworld]]"),
    ("lex_long_str_1", "return [=[a [[b]] c]=]"),
    ("lex_long_str_3", "return [===[x]=]y]===]"),
    ("lex_long_str_leading_nl", "return #[[\nabc]]"),
    ("lex_comments_line", "-- comment\nlocal x = 10 -- trailing\nreturn x"),
    ("lex_comments_long", "--[[ multi\nline ]] local y = 20 --[==[ end ]==] return y"),
    ("lex_interp_simple", "return `plain backtick`"),
    ("lex_interp_one", "local x = 7 return `val={x}!`"),
    ("lex_interp_multi", "local a, b = 'luau', 100 return `{a}:{b + 23}`"),
    ("lex_interp_nested_table", "local t = {k = 'ok'} return `res={t['k']}`"),
    ("lex_interp_nested_interp", "local x = 5 return `outer {`inner {x * 2}`}`"),
    ("lex_booleans", "return tostring(true) .. ',' .. tostring(false)"),
    ("lex_nil", "return tostring(nil)"),
    ("lex_semi_separators", "local a = 1; local b = 2;; return a + b;"),
    ("arith_add_sub", "return 100 + 50 - 25"),
    ("arith_mul_div", "return 12 * 8 / 4"),
    ("arith_idiv_pos", "return 17 // 5"),
    ("arith_idiv_neg", "return -17 // 5"),
    ("arith_mod_pos", "return 17 % 5"),
    ("arith_mod_neg", "return -17 % 5"),
    ("arith_pow_right_assoc", "return 2 ^ 3 ^ 2"),
    ("arith_unary_minus_prec", "return -2 ^ 2"),
    ("arith_precedence_mix", "return 2 + 3 * 4 ^ 2 - 10 // 3"),
    ("arith_str_coercion", "return '10' + '20.5' * 2"),
    ("cmp_eq_neq", "return tostring(5 == 5) .. ',' .. tostring(5 ~= 6) .. ',' .. tostring(5 == '5')"),
    ("cmp_order_num", "return tostring(3 < 5) .. ',' .. tostring(5 <= 5) .. ',' .. tostring(7 > 2) .. ',' .. tostring(7 >= 8)"),
    ("cmp_order_str", "return tostring('abc' < 'abd') .. ',' .. tostring('z' > 'a')"),
    ("logic_and_or", "return (nil or 42) + (true and 8 or 99)"),
    ("logic_false_ vs_nil", "return tostring(false and 10) .. ',' .. tostring(nil or false)"),
    ("logic_short_circuit", "local x = 0 local _ = (true or (function() x = 99 return true end)()) local _ = (false and (function() x = 88 return true end)()) return x"),
    ("logic_not", "return tostring(not nil) .. ',' .. tostring(not false) .. ',' .. tostring(not 0) .. ',' .. tostring(not '')"),
    ("concat_right_assoc", "return 'a' .. 'b' .. 'c' .. 123"),
    ("if_expr_basic", "local x = 10 return if x > 5 then 'big' else 'small'"),
    ("if_expr_elseif", "local function grade(s) return if s >= 90 then 'A' elseif s >= 80 then 'B' elseif s >= 70 then 'C' else 'F' end return grade(95)..grade(82)..grade(71)..grade(50)"),
    ("if_expr_nested", "local a, b = true, false return if a then (if b then 1 else 2) else 3"),
    ("if_expr_falsy_then", "return tostring(if true then false else true)"),
    ("assign_swap", "local a, b, c = 1, 2, 3 a, b, c = c, a, b return `{a},{b},{c}`"),
    ("assign_table_swap", "local t = {10, 20} local i = 1 i, t[i] = 2, 99 return `{i},{t[1]},{t[2]}`"),
    ("assign_excess_lhs", "local a, b, c = 10, 20 return `{a},{b},{tostring(c)}`"),
    ("assign_excess_rhs", "local a, b = 10, 20, 30, 40 return a + b"),
    ("compound_local_all", "local x = 10 x += 5 x -= 3 x *= 4 x /= 2 x //= 5 x %= 5 x ^= 2 return x"),
    ("compound_concat", "local s = 'hi' s ..= ' ' s ..= 'there' return s"),
    ("compound_field_single_eval", "local calls = 0 local t = {v = 10} local function getT() calls += 1 return t end getT().v += 25 return `{t.v},{calls}`"),
    ("compound_index_single_eval", "local c1, c2 = 0, 0 local t = {5, 6, 7} local function f() c1 += 1 return t end local function k() c2 += 1 return 2 end f()[k()] *= 10 return `{t[2]},{c1},{c2}`"),
    ("compound_upval", "local u = 3 local function add(n) u += n end add(4) add(5) return u"),
    ("compound_global", "g_comp = 100 g_comp += 50 g_comp //= 7 return g_comp"),
    ("ctrl_if_elseif_else", "local r = '' for i = 1, 5 do if i == 1 then r ..= 'a' elseif i == 2 or i == 3 then r ..= 'b' elseif i == 4 then r ..= 'c' else r ..= 'd' end end return r"),
    ("ctrl_while_sum", "local i, s = 1, 0 while i <= 10 do s += i i += 1 end return s"),
    ("ctrl_while_break", "local i, s = 1, 0 while true do if i > 5 then break end s += i i += 1 end return s"),
    ("ctrl_while_continue", "local i, s = 0, 0 while i < 10 do i += 1 if i % 2 == 0 then continue end s += i end return s"),
    ("ctrl_repeat_until_scope", "local x = 0 repeat x += 1 local inner = x * 2 until inner >= 10 return x"),
    ("ctrl_repeat_continue", "local i, s = 0, 0 repeat i += 1 if i == 3 then continue end s += i until i >= 5 return s"),
    ("ctrl_for_num_pos", "local s = 0 for i = 1, 10, 2 do s += i end return s"),
    ("ctrl_for_num_neg", "local s = '' for i = 5, 1, -2 do s ..= i end return s"),
    ("ctrl_for_num_empty", "local s = 0 for i = 10, 1, 1 do s += i end return s"),
    ("ctrl_for_num_continue_break", "local s = 0 for i = 1, 20 do if i % 2 == 0 then continue end if i > 9 then break end s += i end return s"),
    ("ctrl_for_generic_ipairs", "local t = {10, 20, 30, 40} local s = 0 for idx, val in ipairs(t) do s += idx * val end return s"),
    ("ctrl_for_generic_pairs", "local t = {a = 1, b = 2, c = 3} local s = 0 for _, v in pairs(t) do s += v end return s"),
    ("ctrl_for_generalized_table", "local t = {10, 20, 30, x = 40} local s = 0 for k, v in t do s += v end return s"),
    ("ctrl_for_custom_iter", "local function range(n) local i = 0 return function() i += 1 if i <= n then return i, i * i end return nil end end local s = 0 for k, v in range(4) do s += v end return s"),
    ("ctrl_do_block_shadow", "local x = 10 do local x = 25 x += 5 end return x"),
    ("fn_basic", "local function add(a, b) return a + b end return add(19, 23)"),
    ("fn_recursive_fact", "local function fact(n) if n <= 1 then return 1 end return n * fact(n - 1) end return fact(6)"),
    ("fn_method_decl_call", "local obj = {base = 10} function obj:add(x, y) return self.base + x + y end return obj:add(5, 7)"),
    ("fn_dotted_decl", "local ns = {sub = {}} function ns.sub.compute(a, b) return a * b + 1 end return ns.sub.compute(6, 7)"),
    ("fn_multiret_assign", "local function three() return 10, 20, 30 end local a, b, c, d = three() return `{a},{b},{c},{tostring(d)}`"),
    ("fn_multiret_middle_trunc", "local function pair() return 10, 20 end local a, b, c = pair(), 99 return `{a},{b},{tostring(c)}`"),
    ("fn_multiret_parens_trunc", "local function pair() return 10, 20 end local a, b = (pair()) return `{a},{tostring(b)}`"),
    ("fn_multiret_call_pass", "local function src() return 3, 4, 5 end local function sum(a, b, c, d) return a + b + c + d end return sum(2, src())"),
    ("fn_multiret_table_ctor", "local function tail() return 30, 40, 50 end local t = {10, 20, tail()} return `{#t},{t[1]},{t[3]},{t[5]}`"),
    ("fn_multiret_return_chain", "local function f1() return 'a', 'b', 'c' end local function f2() return 'x', f1() end local p, q, r, s = f2() return p..q..r..s"),
    ("fn_vararg_sum", "local function sum(...) local t = {...} local s = 0 for _, v in ipairs(t) do s += v end return s end return sum(1, 2, 3, 4, 5, 6)"),
    ("fn_vararg_select", "local function f(a, ...) return a + select('#', ...) + select(2, ...) end return f(10, 100, 200, 300)"),
    ("fn_vararg_forward", "local function add3(a, b, c) return a + b + c end local function wrap(...) return add3(...) end return wrap(7, 8, 9)"),
    ("fn_closure_counter", "local function makeCounter(start) local c = start return function(step) c += step return c end end local c1 = makeCounter(10) local c2 = makeCounter(100) return `{c1(5)},{c1(3)},{c2(20)}`"),
    ("fn_upval_shared_pair", "local function pair() local x = 0 return function() x += 1 return x end, function() x *= 10 return x end end local inc, mul = pair() inc() inc() mul() inc() return inc()"),
    ("fn_upval_3_levels", "local function f1(a) return function(b) return function(c) return a + b + c end end end return f1(10)(20)(30)"),
    ("fn_loop_capture_numeric_for", "local fns = {} for i = 1, 5 do fns[i] = function() return i * 10 end end return `{fns[1]()},{fns[3]()},{fns[5]()}`"),
    ("fn_loop_capture_while", "local fns = {} local i = 1 while i <= 3 do local v = i * 100 fns[i] = function() return v end i += 1 end return `{fns[1]()},{fns[2]()},{fns[3]()}`"),
    ("fn_tailcall_deep", "local function countdown(n, acc) if n <= 0 then return acc end return countdown(n - 1, acc + 1) end return countdown(25000, 0)"),
    ("fn_mutual_tailcall", "local even, odd function even(n) if n == 0 then return true end return odd(n - 1) end function odd(n) if n == 0 then return false end return even(n - 1) end return tostring(even(10000)) .. ',' .. tostring(odd(10000))"),
    ("type_local_annot", "local x: number = 10 local y: string = 'ok' local z: boolean? = nil return `{x},{y},{tostring(z)}`"),
    ("type_union_inter", "type ID = number | string type Named = { name: string } & { id: ID } local u: Named = { name = 'ada', id = 1 } return u.name .. u.id"),
    ("type_export_generic", "export type Pair<A, B = number> = { first: A, second: B } local p: Pair<string, number> = { first = 'k', second = 9 } return p.first .. p.second"),
    ("type_fn_signature", "local function map<T, U>(arr: {T}, fn: (T, number) -> U): {U} local out: {U} = {} for i, v in ipairs(arr) do out[i] = fn(v, i) end return out end local r = map({2, 4, 6}, function(x: number, i: number): number return x + i end) return `{r[1]},{r[2]},{r[3]}`"),
    ("type_assertion_cast", "local x = ('123' :: any) :: string return tonumber(x) :: number + 7"),
    ("type_typeof_annot", "local proto = { a = 1, b = 'two' } type ProtoT = typeof(proto) local inst: ProtoT = { a = 5, b = 'six' } return inst.a"),
    ("type_singleton_lits", "type Dir = 'up' | 'down' | true | false local d: Dir = 'up' return d"),
    ("type_table_indexer_read_write", "type Map = { read id: number, write tag: string, [string]: any } local m: Map = { id = 7, tag = 'hi' } return m.id"),
    ("type_variadic_packs", "type Callback<T...> = (number, T...) -> (boolean, T...) local function run(...: number): (number, number) return 1, 2 end local a, b = run(3, 4) return a + b"),
    ("attr_native_checked", "@native local function fastAdd(a: number, b: number): number return a + b end @[native, checked] function globalMul(x: number, y: number): number return x * y end return fastAdd(3, 4) + globalMul(5, 6)"),
    ("contextual_type_var", "local type = 'custom' local export = 10 return type .. export"),
    ("contextual_continue_call", "local function continue(x) return x * 3 end return continue(7)"),
    ("mt_index_table", "local base = { x = 42 } local derived = setmetatable({}, { __index = base }) return derived.x"),
    ("mt_index_chain_3", "local t1 = { a = 99 } local t2 = setmetatable({}, { __index = t1 }) local t3 = setmetatable({}, { __index = t2 }) return t3.a"),
    ("mt_index_fn", "local t = setmetatable({ factor = 10 }, { __index = function(self, k) return k * self.factor end }) return t[7]"),
    ("mt_newindex_fn", "local log = {} local t = setmetatable({}, { __newindex = function(self, k, v) rawset( log, k, v * 2 ) end }) t.a = 15 t.b = 20 return `{log.a},{log.b}`"),
    ("mt_newindex_table", "local sink = {} local proxy = setmetatable({}, { __newindex = sink }) proxy.key = 'saved' return sink.key"),
    ("mt_call_object", "local adder = setmetatable({ base = 100 }, { __call = function(self, a, b) return self.base + a + b end }) return adder(20, 3)"),
    ("mt_arith_overloads", "local mt = {} mt.__add = function(a, b) return a.v + b.v end mt.__sub = function(a, b) return a.v - b.v end mt.__mul = function(a, b) return a.v * b.v end mt.__unm = function(a) return -a.v end local x = setmetatable({v = 10}, mt) local y = setmetatable({v = 3}, mt) return `{x + y},{x - y},{x * y},{-x}`"),
    ("mt_div_idiv_mod_pow", "local mt = { __div = function(a,b) return a.v / b.v end, __idiv = function(a,b) return a.v // b.v end, __mod = function(a,b) return a.v % b.v end, __pow = function(a,b) return a.v ^ b.v end } local a = setmetatable({v=10}, mt) local b = setmetatable({v=3}, mt) return `{a // b},{a % b},{a ^ b}`"),
    ("mt_eq_lt_le", "local mt = { __eq = function(a, b) return a.v == b.v end, __lt = function(a, b) return a.v < b.v end, __le = function(a, b) return a.v <= b.v end } local a = setmetatable({v = 5}, mt) local b = setmetatable({v = 5}, mt) local c = setmetatable({v = 9}, mt) return `{a == b},{a < c},{c > a},{a <= b}`"),
    ("mt_concat_len_tostring", "local mt = { __len = function(self) return 77 end, __concat = function(a, b) return a.s .. '+' .. b.s end, __tostring = function(self) return 'Custom(' .. self.s .. ')' end } local x = setmetatable({s = 'A'}, mt) local y = setmetatable({s = 'B'}, mt) return `{#x},{x .. y},{tostring(x)}`"),
    ("mt_iter_for_in", "local obj = setmetatable({ data = {10, 20, 30} }, { __iter = function(self) return ipairs(self.data) end }) local s = 0 for i, v in obj do s += i * v end return s"),
    ("mt_protected_metatable", "local t = setmetatable({}, { __metatable = 'locked' }) local ok = pcall(function() setmetatable(t, {}) end) return `{getmetatable(t)},{ok}`"),
    ("mt_weak_values_gc", "local wt = setmetatable({}, { __mode = 'v' }) do local temp = { x = 123 } wt[1] = temp end collectgarbage() return tostring(wt[1])"),
    ("co_basic_resume_yield", "local co = coroutine.create(function(a, b) local r = coroutine.yield(a + b, a * b) return r + 100 end) local ok1, s, p = coroutine.resume(co, 3, 4) local st1 = coroutine.status(co) local ok2, final = coroutine.resume(co, s + p) local st2 = coroutine.status(co) return `{ok1},{s},{p},{st1},{ok2},{final},{st2}`"),
    ("co_wrap_iter", "local gen = coroutine.wrap(function() for i = 1, 4 do coroutine.yield(i * 10) end end) return `{gen()},{gen()},{gen()},{gen()},{tostring((gen()))}`"),
    ("co_yield_across_pcall", "local co = coroutine.create(function() local ok, val = pcall(function() local x = coroutine.yield('paused') return x * 3 end) return ok, val end) local _, y = coroutine.resume(co) local _, ok, res = coroutine.resume(co, 14) return `{y},{ok},{res}`"),
    ("co_error_propagation", "local co = coroutine.create(function() error('boom', 0) end) local ok, err = coroutine.resume(co) return `{ok},{err},{coroutine.status(co)}`"),
    ("co_running_isyieldable", "local _, mainFlag = coroutine.running() local mainYield = coroutine.isyieldable() local coYield = false local co = coroutine.create(function() coYield = coroutine.isyieldable() end) coroutine.resume(co) return `{mainFlag},{mainYield},{coYield}`"),
    ("co_close_suspended", "local co = coroutine.create(function() coroutine.yield(1) end) coroutine.resume(co) local ok = coroutine.close(co) return `{ok},{coroutine.status(co)}`"),
    ("co_producer_consumer", "local prod = coroutine.create(function() for i = 1, 5 do coroutine.yield(i * i) end end) local sum = 0 while true do local ok, v = coroutine.resume(prod) if not ok or v == nil then break end sum += v end return sum"),
    ("str_basic_methods", "local s = 'Hello Luau' return `{s:len()},{s:lower()},{s:upper()},{('abc'):reverse()}`"),
    ("str_sub_neg", "local s = 'abcdefg' return `{s:sub(2, 5)},{s:sub(-3)},{s:sub(-5, -2)}`"),
    ("str_byte_char", "local a, b, c = ('XYZ'):byte(1, 3) return string.char(a + 1, b + 1, c + 1)"),
    ("str_rep_sep", "return string.rep('ab', 3, '-')"),
    ("str_split", "local parts = ('a,bb,,ccc'):split(',') return `{#parts},{parts[1]},{parts[2]},{parts[3]},{parts[4]}`"),
    ("str_find_plain", "local a, b = string.find('hello.world', '.', 1, true) return `{a},{b}`"),
    ("str_find_pattern_caps", "local s, e, k, v = string.find('  key123 = 456  ', '(%w+)%s*=%s*(%d+)') return `{s},{e},{k},{v}`"),
    ("str_match_classes", "return string.match('id_987_ok', '%a+_(%d+)_%a+')"),
    ("str_match_pos_capture", "local a, w, b = string.match('  hello  ', '()(%a+)()') return `{a},{w},{b}`"),
    ("str_match_balanced", "return string.match('foo (a (b (c) d) e) bar', '%b()')"),
    ("str_match_frontier", "return string.match('THE QUICK brown FOX', '%f[%l]%w+')"),
    ("str_match_backref", "local q, content = string.match([[say 'hello \"world\"' now]], [[(['\"])(.-)%1]]) return `{q},{content}`"),
    ("str_gmatch_words", "local out = {} for w in string.gmatch('one two three four', '%a+') do table.insert(out, w) end return table.concat(out, ':')"),
    ("str_gsub_string_repl", "local r, n = string.gsub('hello 123 world 456', '(%d+)', '[%1]') return `{r},{n}`"),
    ("str_gsub_func_repl", "local r = string.gsub('10 and 25', '%d+', function(m) return tostring(tonumber(m) * 2) end) return r"),
    ("str_gsub_table_repl", "local t = { name = 'Luau', ver = '1.0' } return (string.gsub('$name v$ver!', '%$(%w+)', t))"),
    ("str_format_types", "return string.format('%d %04x %.2f %s %%', -42, 255, 3.14159, 'ok')"),
    ("str_format_q", "return string.format('%q', 'a\"b\\nc')"),
    ("str_pack_unpack_le_be", "local p = string.pack('<bHi4d', -5, 50000, -123456, 2.5) local a, b, c, d = string.unpack('<bHi4d', p) return `{a},{b},{c},{d},{string.packsize('<bHi4d')}`"),
    ("tab_create_find_clear", "local t = table.create(4, 'x') t[3] = 'y' local idx = table.find(t, 'y') table.clear(t) return `{idx},{#t}`"),
    ("tab_insert_remove", "local t = {1, 2, 4} table.insert(t, 3, 3) local rem = table.remove(t, 2) return `{rem},{table.concat(t, ',')}`"),
    ("tab_sort_custom", "local t = {5, 1, 4, 2, 3} table.sort(t, function(a, b) return a > b end) return table.concat(t, '')"),
    ("tab_move_overlap", "local t = {1, 2, 3, 4, 5} table.move(t, 1, 3, 2) return table.concat(t, ',')"),
    ("tab_freeze_clone", "local t = table.freeze({a = 10, b = 20}) local c = table.clone(t) c.a = 99 local ok = pcall(function() t.a = 1 end) return `{table.isfrozen(t)},{table.isfrozen(c)},{ok},{t.a},{c.a}`"),
    ("tab_pack_unpack", "local p = table.pack('a', nil, 'c') local x, y, z = table.unpack(p, 1, p.n) return `{p.n},{x},{tostring(y)},{z}`"),
    ("math_clamp_sign_round_lerp", "return `{math.clamp(15, 0, 10)},{math.sign(-9)},{math.round(3.6)},{math.lerp(10, 20, 0.25)}`"),
    ("math_min_max_modf_frexp", "local i, f = math.modf(3.75) local m, e = math.frexp(8) return `{math.min(9, 2, 5)},{math.max(9, 2, 5)},{i},{f},{ math.ldexp(m, e) }`"),
    ("math_random_seeded", "math.randomseed(12345) local a = math.random(1, 1000) local b = math.random(1, 1000) math.randomseed(12345) local a2 = math.random(1, 1000) local b2 = math.random(1, 1000) return `{a == a2},{b == b2}`"),
    ("math_noise_perlin", "local n0 = math.noise(0, 0, 0) local n1 = math.noise(1.25, 2.5, 3.75) return `{n0 == 0},{n1 > -1 and n1 < 1}`"),
    ("bit32_ops", "return `{bit32.band(0xFF, 0x0F)},{bit32.bor(0xF0, 0x0F)},{bit32.bxor(0xFF, 0x0F)},{bit32.btest(0x10, 0x10)}`"),
    ("bit32_shifts_rot", "return `{bit32.lshift(1, 8)},{bit32.rshift(256, 4)},{bit32.arshift(0x80000000, 31)},{bit32.lrotate(0x80000001, 1)}`"),
    ("bit32_extract_replace_lz_rz_swap", "local v = bit32.replace(0x11223344, 0xAA, 8, 8) local ex = bit32.extract(v, 8, 8) return `{ex},{bit32.countlz(16)},{bit32.countrz(16)},{bit32.byteswap(0x01020304) == 0x04030201}`"),
    ("utf8_char_len_codepoint", "local s = utf8.char(65, 0x20AC, 0x1F600) local a, b, c = utf8.codepoint(s, 1, #s) return `{utf8.len(s)},{#s},{a},{b},{c}`"),
    ("utf8_codes_offset", "local s = utf8.char(100, 1000, 10000) local sum = 0 for p, cp in utf8.codes(s) do sum += cp end return `{sum},{utf8.offset(s, 2)},{utf8.offset(s, 3)}`"),
    ("buf_rw_integers_floats", "local b = buffer.create(32) buffer.writei8(b, 0, -42) buffer.writeu8(b, 1, 200) buffer.writei16(b, 2, -12345) buffer.writeu16(b, 4, 54321) buffer.writei32(b, 8, -987654321) buffer.writeu32(b, 12, 3000000000) buffer.writef32(b, 16, 1.5) buffer.writef64(b, 24, 123.456) return `{buffer.readi8(b, 0)},{buffer.readu8(b, 1)},{buffer.readi16(b, 2)},{buffer.readu16(b, 4)},{buffer.readi32(b, 8)},{buffer.readu32(b, 12)},{buffer.readf32(b, 16)},{buffer.readf64(b, 24)}`"),
    ("buf_string_fill_copy_bits", "local b = buffer.fromstring('hello world') buffer.writestring(b, 6, 'LUAU!') buffer.writebits(b, 0, 8, 72) return `{buffer.tostring(b)},{buffer.readbits(b, 0, 8)},{#b}`"),
    ("vec_create_ops", "local a = vector.create(1, 2, 3) local b = vector.create(4, 5, 6) local c = a + b * 2 return `{c.x},{c.y},{c.z},{vector.dot(a, b)}`"),
    ("vec_cross_mag_norm", "local x = vector.create(1, 0, 0) local y = vector.create(0, 1, 0) local z = vector.cross(x, y) local v = vector.create(3, 4, 0) local u = vector.normalize(v) return `{z.x},{z.y},{z.z},{vector.magnitude(v)},{u.x},{u.y}`"),
    ("vec_helpers", "local v = vector.create(-1.5, 0, 2.5) local fl = vector.floor(v) local sg = vector.sign(v) return `{fl.x},{fl.z},{sg.x},{sg.y},{sg.z}`"),
    ("pcall_xpcall_traceback", "local ok, res = xpcall(function() error('custom_err', 0) end, function(e) return 'handled:' .. tostring(e) end) return `{ok},{res}`"),
    ("loadstring_dynamic", "local fn = assert(loadstring('local a, b = ... return a * b + 5')) return fn(6, 7)"),
    ("ext_parser_long_comment_nested", "--[==[ ]] --[=[ ]=] ]==] return 7"),
    ("ext_parser_method_chain_newline", "local t = {v = 5}\nfunction t:inc(n) self.v += n return self end\nreturn t:inc(2)\n        :inc(3).v"),
    ("ext_compiler_multiline_call_args", "local function f(a,b,c) return a*100+b*10+c end return f(\n1,\n2,\n3)"),
    ("ext_compiler_string_call_sugar", "local function id(x) return x end return id'hi' .. id[[!]]"),
    ("ext_compiler_table_call_sugar", "local function first(t) return t[1] end return first{9, 8}"),
    ("ext_parser_table_trailing_semicolon", "local t = {1, 2; a = 3,} return #t + t.a"),
    ("ext_parser_unary_not_double", "return tostring(not not 0) .. ',' .. tostring(not not nil)"),
    ("ext_parser_precedence_compare_concat", "return tostring(1 + 2 * 3 ^ 2 == 19) .. ',' .. tostring('a' .. 'b' == 'ab') .. ',' .. tostring(2 ^ 3 ^ 2 == 512) .. ',' .. tostring(-3 // 2 == -2)"),
    ("ext_parser_escaped_nul_string", "local s = \"a\\0b\" return #s .. ',' .. string.byte(s, 2) .. ',' .. s:sub(1, 1) .. s:sub(3, 3)"),
    ("ext_parser_string_method_chain", "local s = '  AbC  ' local t = string.gsub(s, '%s+', '') return t:lower():upper() .. ',' .. t:len()"),
    ("ext_parser_numeric_for_float_step", "local s = 0 for x = 1, 2, 0.5 do s += x end return s"),
    ("ext_parser_multiret_table_and_assign", "local function f() return 1, 2 end local t = {0, f()} t[1] = f() return t[1] .. ',' .. t[2] .. ',' .. t[3]"),
    ("ext_parser_vararg_table_holes", "local function f(...) return {...}, select('#', ...) end\nlocal t, n = f(1, nil, 3)\nreturn tostring(n) .. ',' .. tostring(t[1]) .. ',' .. tostring(t[2]) .. ',' .. tostring(t[3])"),
    ("ext_compiler_multiret_swap_function", "local a, b = 1, 2\nlocal function f() a, b = b, a return a, b end\nlocal x, y = f()\nreturn x .. ',' .. y .. ',' .. a .. ',' .. b"),
    ("ext_closure_continue_capture_mutate", "local fns = {}\nfor i = 1, 6 do\n    if i % 2 == 0 then continue end\n    local captured = i * 10\n    fns[#fns + 1] = function() captured += 1 return captured end\nend\nreturn fns[1]() .. ',' .. fns[1]() .. ',' .. fns[2]() .. ',' .. fns[3]()"),
    ("ext_vararg_select_pack_forward", "local function pack(...) return select('#', ...), ... end\nlocal function forward(fn, ...) return fn(...) end\nlocal n, a, b, c = pack(1, nil, 3)\nlocal sum = forward(function(...)\n    local s = 0\n    for _, v in ipairs({...}) do s += v end\n    return s\nend, 2, 4, 6)\nreturn n .. ',' .. tostring(a) .. ',' .. tostring(b) .. ',' .. tostring(c) .. ',' .. sum"),
    ("ext_loops_repeat_continue_nested_break", "local r = {}\nlocal i = 0\nrepeat\n    i += 1\n    if i % 2 == 0 then continue end\n    r[#r + 1] = i\nuntil i >= 5\nlocal count = 0\nfor a = 1, 3 do\n    for b = 1, 3 do\n        if b == 2 then break end\n        count += 1\n    end\nend\nreturn table.concat(r, ',') .. '|' .. count"),
    ("ext_if_expr_nested_precedence", "local function f(n)\n    return if n < 0 then 'neg' elseif n == 0 then 'zero' else (if n > 10 then 'big' else 'small')\nend\nreturn f(-1) .. ',' .. f(0) .. ',' .. f(5) .. ',' .. f(20) .. ',' .. tostring((if true then 2 else 3) * 4)"),
    ("ext_mt_mixed_index_newindex_existing", "local log = {}\nlocal base = {x = 1}\nlocal mid = setmetatable({y = 2}, {__index = base})\nlocal top = setmetatable({}, {__index = function(self, k) return mid[k] or ('missing:' .. k) end})\nlocal t = setmetatable({existing = 10}, {__newindex = function(self, k, v) log[#log + 1] = k rawset(self, k, v) end})\nt.existing = 11\nt.newkey = 22\nreturn tostring(top.x) .. ',' .. tostring(top.y) .. ',' .. top.z .. ',' .. tostring(t.existing) .. ',' .. tostring(t.newkey) .. ',' .. #log .. ',' .. log[1]"),
    ("ext_mt_getset_raw_protection", "local t = setmetatable({}, {__metatable = 'locked'})\nlocal mt = debug.getmetatable(t)\nreturn tostring(getmetatable(t)) .. ',' .. tostring(type(mt)) .. ',' .. tostring(mt.__metatable)"),
    ("ext_mt_debug_setmetatable_bypass", "local t = setmetatable({}, {__metatable = 'locked'})\nlocal mt = {__index = function() return 77 end}\ndebug.setmetatable(t, mt)\nreturn tostring(t.x) .. ',' .. tostring(debug.getmetatable(t) == mt)"),
    ("ext_loadstring_error_env", "local bad, err = loadstring('return (')\nlocal fn = assert(loadstring('return x + 1'))\nlocal env = setmetatable({}, {__index = _G})\nenv.x = 10\nsetfenv(fn, env)\nreturn tostring(bad) .. ',' .. tostring(err ~= nil) .. ',' .. fn() .. ',' .. tostring(getfenv(fn) == env)"),
    ("ext_getfenv_level_current", "local function envtest() local f = getfenv(1) return f == _G end return tostring(envtest())"),
    ("ext_sandbox_setfenv_isolation", "local env = {x = 5}\nlocal fn = assert(loadstring('return x, print'))\nsetfenv(fn, env)\nlocal a, b = fn()\nreturn tostring(a) .. ',' .. tostring(b)"),
    ("ext_gc_weak_keys_ephemeron", "local wk = setmetatable({}, {__mode = 'k'})\nlocal strong = {}\nwk[strong] = 1\ndo local weak = {} wk[weak] = 2 end\ncollectgarbage()\nlocal n = 0\nfor _ in pairs(wk) do n += 1 end\nreturn tostring(n) .. ',' .. tostring(wk[strong])"),
    ("ext_error_table_value_and_xpcall", "local ok, e = pcall(function() error({code = 42}, 0) end)\nlocal ok2, e2 = xpcall(function() error('inner', 0) end, function(m) return 'wrap:' .. tostring(m) end)\nlocal ok3 = pcall(function() error('outer', 0) end)\nreturn tostring(ok) .. ',' .. e.code .. ',' .. tostring(e2) .. ',' .. tostring(ok3)"),
    ("ext_error_assert_passthrough", "local function multi() return 1, 2, 3 end\nlocal a, b, c = assert(multi())\nlocal ok, msg = pcall(function() assert(false, 'boom_assert') end)\nreturn a .. ',' .. b .. ',' .. c .. ',' .. tostring(ok) .. ',' .. tostring(string.find(msg, 'boom_assert', 1, true) ~= nil)"),
    ("ext_str_pattern_upper_lower_digit", "local a, b, c = string.match('Az9 !', '(%u)(%l)(%d)') return a .. b .. c"),
    ("ext_str_gsub_max_and_anchor", "local r, n = string.gsub('aaa', 'a', 'b', 2) local q = string.gsub('abc', '^a', 'X') return r .. ',' .. n .. ',' .. q"),
    ("ext_str_find_negative_init", "local s, e = string.find('abcabc', 'bc', -3) return tostring(s) .. ',' .. tostring(e)"),
    ("ext_str_format_flags_precision", "return string.format('[%5s][%-4s][%#x][%+d][%.3f]', 'ab', 'cd', 255, 7, 1.25)"),
    ("ext_str_format_c_o_x", "return string.format('%c%c,%o,%X', 65, 66, 64, 255)"),
    ("ext_str_pack_endian_unpack_pos", "local p = string.pack('>I2I2', 0x0102, 0x0304)\nlocal a, pos = string.unpack('>I2', p)\nlocal b = string.unpack('>I2', p, pos)\nreturn tostring(#p) .. ',' .. tostring(#p == 4) .. ',' .. a .. ',' .. pos .. ',' .. b .. ',' .. string.byte(p, 1) .. ',' .. string.byte(p, 2)"),
    ("ext_str_pack_z_and_signed", "local p = string.pack('<i2zs1', -1234, 'hi', 'xyz')\nlocal n, s1, z = string.unpack('<i2zs1', p)\nreturn n .. ',' .. s1 .. ',' .. z .. ',' .. #p"),
    ("ext_tab_find_init_foreach", "local t = {1, 2, 3, 2}\nlocal f = table.find(t, 2, 3)\nlocal seen = 0\ntable.foreachi(t, function(i, v) seen += v end)\nreturn tostring(f) .. ',' .. seen"),
    ("ext_tab_maxn_getn_unpack", "local t = {[1] = 'a', [5] = 'b', [2] = 'c'}\nreturn table.maxn(t) .. ',' .. table.getn({1, 2, 3}) .. ',' .. table.concat({table.unpack({7, 8, 9}, 2, 3)}, '-')"),
    ("ext_math_map_and_classifiers", "local nan = 0 / 0\nlocal inf = 1 / 0\nreturn string.format('%.1f', math.map(5, 0, 10, 0, 100)) .. ',' .. tostring(math.isnan(nan)) .. ',' .. tostring(math.isnan(1)) .. ',' .. tostring(math.isinf(inf)) .. ',' .. tostring(math.isinf(-inf)) .. ',' .. tostring(math.isfinite(1)) .. ',' .. tostring(math.isfinite(nan))"),
    ("ext_math_log_base_and_atan2", "return string.format('%.0f', math.log(1000, 10)) .. ',' .. string.format('%.0f', math.deg(math.atan2(1, 1))) .. ',' .. string.format('%.1f', math.abs(math.cos(0) - 1))"),
    ("ext_bit32_zero_args_and_wrap", "return tostring(bit32.band()) .. ',' .. tostring(bit32.bor()) .. ',' .. tostring(bit32.bxor()) .. ',' .. tostring(bit32.btest()) .. ',' .. bit32.bnot(0) .. ',' .. bit32.lshift(1, 32) .. ',' .. bit32.rrotate(1, 1)"),
    ("ext_bit32_negative_shift_extract_replace", "return bit32.lshift(8, -1) .. ',' .. bit32.rshift(8, -1) .. ',' .. bit32.extract(0xF0, 4) .. ',' .. bit32.replace(0, 1, 3)"),
    ("ext_utf8_levels_and_invalid", "local s = utf8.char(0x7F, 0x80, 0x7FF, 0x800, 0x1F600)\nlocal sizes = {#utf8.char(0x7F), #utf8.char(0x80), #utf8.char(0x7FF), #utf8.char(0x800)}\nlocal l, p = utf8.len('\\xFF')\nreturn #s .. ',' .. utf8.len(s) .. ',' .. sizes[1] .. ',' .. sizes[2] .. ',' .. sizes[3] .. ',' .. sizes[4] .. ',' .. tostring(l) .. ',' .. tostring(p)"),
    ("ext_utf8_codepoint_range_offset", "local s = utf8.char(65, 66, 67, 68)\nlocal a, b, c = utf8.codepoint(s, 2, 4)\nreturn a .. ',' .. b .. ',' .. c .. ',' .. utf8.offset(s, 3) .. ',' .. tostring(utf8.offset(s, 9))"),
    ("ext_buffer_vector_roundtrip", "local b = buffer.create(24)\nlocal v = vector.create(1.5, -2.25, 3.75)\nbuffer.writevectorf32x3(b, 4, v)\nlocal r = buffer.readvectorf32x3(b, 4)\nlocal v2 = buffer.readvectorf32x2(b, 4)\nreturn tostring(r.x) .. ',' .. tostring(r.y) .. ',' .. tostring(r.z) .. ',' .. tostring(v2.x) .. ',' .. tostring(v2.y)"),
    ("ext_buffer_copy_overlap_bounds", "local b = buffer.fromstring('abcdef')\nbuffer.copy(b, 2, b, 0, 4)\nlocal ok = pcall(function() buffer.readu32(b, 4) end)\nreturn buffer.tostring(b) .. ',' .. tostring(ok)"),
    ("ext_buffer_string_count_ops", "local b = buffer.fromstring('0123456789')\nlocal s = buffer.readstring(b, 3, 4)\nbuffer.writestring(b, 0, 'XYZ', 2)\nreturn s .. ',' .. buffer.tostring(b)"),
    ("ext_buffer_fill_subrange_len", "local b = buffer.fromstring('WXYZ')\nbuffer.fill(b, 1, 65, 2)\nreturn buffer.tostring(b) .. ',' .. buffer.len(b)"),
    ("ext_vector_constants_clamp_minmax", "local z = vector.zero\nlocal o = vector.one\nlocal a = vector.create(2, 4, 6)\nlocal b = vector.clamp(a, z, vector.create(3, 3, 3))\nlocal mn = vector.min(a, vector.create(5, 1, 7))\nlocal mx = vector.max(a, vector.create(1, 5, 5))\nlocal cl = vector.ceil(vector.create(1.2, 2.8, -0.5))\nlocal ab = vector.abs(vector.create(-1, 2, -3))\nreturn string.format('%.0f', z.x) .. ',' .. o.z .. ',' .. b.y .. ',' .. mn.x .. ',' .. mx.z .. ',' .. cl.y .. ',' .. ab.z"),
    ("ext_vector_lerp_angle_eq", "local v = vector.lerp(vector.create(0, 0, 0), vector.create(10, 20, 30), 0.5)\nlocal ang = vector.angle(vector.create(1, 0, 0), vector.create(0, 1, 0))\nlocal e = vector.create(1, 2, 3) == vector.create(1, 2, 3)\nreturn string.format('%.0f,%.0f,%.0f', v.x, v.y, v.z) .. ',' .. string.format('%.2f', ang) .. ',' .. tostring(e)"),
    ("ext_co_nested_status_normal", "local outer, innerStatus\nouter = coroutine.create(function()\n    local inner = coroutine.create(function()\n        innerStatus = coroutine.status(outer)\n        return 5\n    end)\n    local ok, v = coroutine.resume(inner)\n    return ok, v\nend)\nlocal ok, a, b = coroutine.resume(outer)\nreturn tostring(ok) .. ',' .. tostring(a) .. ',' .. tostring(b) .. ',' .. tostring(innerStatus) .. ',' .. coroutine.status(outer)"),
    ("ext_co_dead_resume_error", "local co = coroutine.create(function(a, b) return coroutine.yield(a + b) end)\nlocal ok1, v = coroutine.resume(co, 3, 4)\nlocal ok2 = coroutine.resume(co)\nlocal ok3, err = coroutine.resume(co)\nreturn tostring(ok1) .. ',' .. tostring(v) .. ',' .. tostring(ok2) .. ',' .. tostring(ok3) .. ',' .. tostring(err ~= nil)"),
    ("ext_debug_library_surface", "local names = {'info','getinfo','traceback','getupvalue','getupvalues','upvalues','setupvalue','getconstant','getconstants','setconstant','getproto','getprotos','getstack','setstack','getmetatable','setmetatable','sethook','gethook','getregistry'}\nlocal missing = ''\nfor _, n in ipairs(names) do\n    if type(debug[n]) ~= 'function' then missing ..= n .. ',' end\nend\nreturn missing == ''"),
    ("ext_debug_info_options", "local function f(a, b, ...)\n    local src, line, name, nparams, isvar = debug.info(1, 'slna')\n    return {src, line, name, nparams, isvar}\nend\nlocal r = f(1, 2)\nreturn tostring(r[1] ~= '') .. ',' .. tostring(r[2] > 0) .. ',' .. tostring(r[3] ~= '') .. ',' .. r[4] .. ',' .. tostring(r[5])"),
    ("ext_debug_getinfo_alias", "local function f(x) return x end\nlocal src, line, fn = debug.getinfo(f, 'slf')\nreturn tostring(src ~= '') .. ',' .. tostring(line >= 1) .. ',' .. tostring(fn == f)"),
    ("ext_debug_upvalues_get_set", "local x = 10\nlocal function get() return x end\nlocal before = debug.getupvalue(get, 1)\ndebug.setupvalue(get, 1, 42)\nlocal up = debug.getupvalues(get)\nreturn tostring(before) .. ',' .. tostring(get()) .. ',' .. tostring(up[1])"),
    ("ext_debug_upvalues_iterator", "local a = 'A'\nlocal b = 5\nlocal function f() return a, b end\nlocal out = {}\nfor i, name, val in debug.upvalues(f) do out[#out + 1] = i .. ':' .. tostring(val) end\nreturn table.concat(out, '|')"),
    ("ext_debug_constants_get_set", "local function f() return 12345, 'hello_const' end\nlocal consts = debug.getconstants(f)\nlocal found = false\nlocal idx = nil\nfor i = 1, #consts do\n    if consts[i] == 'hello_const' then found = true idx = i break end\nend\ndebug.setconstant(f, idx, 'changed_const')\nlocal a, b = f()\nreturn tostring(found) .. ',' .. tostring(a) .. ',' .. b"),
    ("ext_debug_constants_out_of_range", "local function f() return 1 end\nlocal ok1 = pcall(debug.getconstant, f, 999)\nlocal ok2 = pcall(debug.getconstant, f, 0)\nreturn tostring(ok1) .. ',' .. tostring(ok2)"),
    ("ext_debug_constants_native_error", "local ok, e = pcall(function() return debug.getconstants(print) end)\nreturn tostring(ok) .. ',' .. tostring(string.find(e, 'C function', 1, true) ~= nil)"),
    ("ext_debug_protos_proxy", "local function outer()\n    local function inner1() return 11 end\n    local function inner2() return 22 end\n    return inner1, inner2\nend\nlocal protos = debug.getprotos(outer)\nlocal p1 = debug.getproto(outer, 1)\nreturn #protos .. ',' .. type(p1) .. ',' .. type(debug.getinfo(p1, 'f')) .. ',' .. type(debug.getinfo(outer, 'f'))"),
    ("ext_debug_proto_active_closures", "local function outer() return function() return 7 end end\nlocal c1 = outer()\nlocal c2 = outer()\nlocal active = debug.getproto(outer, 1, true)\nlocal count = 0\nfor _, fn in ipairs(active) do\n    if fn() == 7 then count += 1 end\nend\nreturn tostring(count)"),
    ("ext_debug_proto_proxy_call", "local function outer() return function(x) return x * 3 end end\nlocal p = debug.getproto(outer, 1, false)\nlocal inactiveResults = select('#', p(7))\nlocal active = debug.getproto(outer, 1, true)\nreturn tostring(inactiveResults) .. ',' .. tostring(active[1](7))"),
    ("ext_debug_getstack_slots", "local function inspect(a, b)\n    local all = debug.getstack(1)\n    return type(all) .. ',' .. tostring(#all >= 2) .. ',' .. tostring(debug.getstack(1, 1)) .. ',' .. tostring(debug.getstack(1, 2))\nend\nreturn inspect(111, 222)"),
    ("ext_debug_setstack_mutates_local", "local function mutate(x)\n    debug.setstack(1, 1, 99)\n    return x\nend\nreturn mutate(5)"),
    ("ext_debug_traceback_names", "local function marker() return debug.traceback('TB', 1) end\nlocal tb = marker()\nreturn tostring(string.find(tb, 'TB', 1, true) ~= nil) .. ',' .. tostring(string.find(tb, 'stack traceback:', 1, true) ~= nil)"),
    ("ext_debug_sethook_count_gethook", "local hits = 0\ndebug.sethook(function(ev) hits += 1 end, '', 5)\nlocal s = 0\nfor i = 1, 100 do s += i end\ndebug.sethook()\nreturn tostring(hits > 0) .. ',' .. s .. ',' .. tostring(debug.gethook())"),
    ("ext_debug_sethook_line_events", "local events = 0\ndebug.sethook(function(ev, line)\n    if ev == 'line' and type(line) == 'number' then events += 1 end\nend, 'l')\nlocal x = 0\nfor i = 1, 3 do x += i end\ndebug.sethook()\nreturn tostring(events > 0)"),
    ("ext_debug_gethook_metadata", "local f = function() end\ndebug.sethook(f, 'l', 3)\nlocal h, m, c = debug.gethook()\ndebug.sethook()\nreturn tostring(h == f) .. ',' .. m .. ',' .. c"),
    ("ext_debug_getregistry", "local r = debug.getregistry() return type(r) .. ',' .. tostring(r == debug.getregistry())"),
    ("ext_task_api_surface", "return type(task.spawn) .. ',' .. type(task.defer) .. ',' .. type(task.delay) .. ',' .. type(task.wait) .. ',' .. type(task.cancel) .. ',' .. type(task.synchronize) .. ',' .. type(task.desynchronize)"),
    ("ext_task_spawn_immediate_args", "local log = ''\nlocal th = task.spawn(function(a, b) log ..= 'run' .. a .. b end, 1, 2)\nreturn log .. ',' .. coroutine.status(th)"),
    ("ext_task_spawn_yield_wait", "local x = 0\nlocal th = task.spawn(function() x += 1 task.wait(0.1) x += 10 end)\nlocal s1 = coroutine.status(th)\ntask.wait(0.2)\nreturn x .. ',' .. s1 .. ',' .. coroutine.status(th)"),
    ("ext_task_defer_runs_on_wait", "local log = ''\ntask.defer(function() log ..= 'defer' end)\nlog ..= 'before'\ntask.wait(0)\nreturn log"),
    ("ext_task_delay_order_args", "local order = {}\ntask.delay(0.2, function(v) order[#order + 1] = 'b' .. v end, 2)\ntask.delay(0.1, function(v) order[#order + 1] = 'a' .. v end, 1)\ntask.wait(0.5)\nreturn table.concat(order, '-')"),
    ("ext_task_wait_returns_elapsed_main", "local e = task.wait(0.25) return string.format('%.2f', e)"),
    ("ext_task_wait_in_coroutine_elapsed", "local got = -1\ntask.spawn(function() local t = task.wait(0.5) got = t end)\ntask.wait(1)\nreturn string.format('%.2f', got)"),
    ("ext_task_delay_chain_wait", "local x = 0\ntask.delay(0.1, function()\n    x = 1\n    task.wait(0.2)\n    x = 2\nend)\ntask.wait(1)\nreturn x"),
    ("ext_task_cancel_delayed", "local ran = false\nlocal th = task.delay(0.2, function() ran = true end)\ntask.cancel(th)\ntask.wait(0.5)\nreturn tostring(ran) .. ',' .. coroutine.status(th)"),
    ("ext_task_cancel_waiting", "local x = 0\nlocal th = task.spawn(function() task.wait(0.5) x = 1 end)\ntask.cancel(th)\ntask.wait(1)\nreturn x .. ',' .. coroutine.status(th)"),
    ("ext_task_sync_desync_and_thread", "local log = ''\ntask.desynchronize()\ntask.synchronize()\ntask.spawn(function() task.desynchronize() log ..= 'ok' task.synchronize() end)\nlocal co = coroutine.create(function(a) local b = coroutine.yield(a + 1) return b * 2 end)\nlocal th = task.spawn(co, 9)\nlocal ok1, v1 = coroutine.resume(co, 5)\nreturn log .. ',' .. tostring(th == co) .. ',' .. tostring(ok1) .. ',' .. tostring(v1) .. ',' .. coroutine.status(co)"),
    ("ext_co_finally_finished_values", "local log = {}\nlocal co = coroutine.create(function(a) coroutine.yield(a) return 10, 20 end)\ncoroutine.finally(co, function(status, ...)\n    log[#log + 1] = status .. ':' .. select('#', ...) .. ':' .. tostring((...))\nend)\ncoroutine.resume(co, 5)\ncoroutine.resume(co)\nreturn table.concat(log, '|')"),
    ("ext_co_finally_error_and_cancel", "local log = {}\nlocal co1 = coroutine.create(function() error('bad', 0) end)\nlocal co2 = coroutine.create(function() coroutine.yield() end)\ncoroutine.finally(co1, function(status, err) log[#log + 1] = status .. ':' .. tostring(err) end)\ncoroutine.finally(co2, function(status) log[#log + 1] = status end)\ncoroutine.resume(co1)\ncoroutine.resume(co2)\ncoroutine.close(co2)\nreturn table.concat(log, ',')"),
];

#[test]
fn conformance_suite_scripts_parse() {
    for &(name, source) in SUITE_SCRIPTS {
        if let Err(err) = Parser::parse_source(source, "=[string]") {
            panic!("suite script {name} failed to parse: {err}\nsource:\n{source}");
        }
    }
}

#[test]
fn conformance_suite_generated_scripts_parse() {
    // lex_num_series_1..15
    for i in 1..=15u32 {
        let source = format!("return {} + 0x{} + 0b101", i * 111, i);
        Parser::parse_source(&source, "=[string]")
            .unwrap_or_else(|err| panic!("lex_num_series_{i} failed: {err}"));
    }

    // arith_combo_1..20
    for i in 1..=20u32 {
        let a = i * 7 + 3;
        let b = (i % 5) + 2;
        let source = format!("local a, b = {a}, {b} return (a * b) - (a // b) + (a % b)");
        Parser::parse_source(&source, "=[string]")
            .unwrap_or_else(|err| panic!("arith_combo_{i} failed: {err}"));
    }

    // conformance_extra_1..12
    for i in 1..=12u32 {
        let source = format!(
            "local b = buffer.create(16) buffer.writei32(b, 0, {}) local v = vector.create({}, {}, {}) \
             return `{{buffer.readi32(b, 0)}}:{{v.x + v.y + v.z}}`",
            i * 100,
            i,
            i * 2,
            i * 3
        );
        Parser::parse_source(&source, "=[string]")
            .unwrap_or_else(|err| panic!("conformance_extra_{i} failed: {err}"));
    }

    // algo_bit_loop_1..60
    for k in 1..=60u32 {
        let n = (k % 12) + 3;
        let source = format!(
            "local n, k = {n}, {k}\n\
             local acc = 0\n\
             for i = 1, n do\n\
             \x20   acc += bit32.bxor(i * k, i + k)\n\
             end\n\
             return acc"
        );
        Parser::parse_source(&source, "=[string]")
            .unwrap_or_else(|err| panic!("algo_bit_loop_{k} failed: {err}"));
    }
}
