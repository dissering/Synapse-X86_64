//! Bounded evaluation positions used by late expression motion. The event order
//! is a dependency chain, with conditional events conservatively kept on it.
//! No event owns AST nodes or serves as proof after the statement is mutated.
use crate::{effects::{self, Effects}, BinaryOperation, LValue, LocalRw, RValue, RcLocal,
    Select, Statement, Traverse};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Position {
    Callee, Receiver, Argument(usize), LhsBase(usize), LhsKey(usize),
    Rhs(usize), Store(usize), Value, Operation,
}

#[derive(Clone, Copy, Debug)]
pub struct Event {
    pub position: Position,
    pub effects: Effects,
    pub read: Option<u64>,
    pub write: Option<u64>,
    pub conditional: bool,
}

#[derive(Default)]
pub struct Order {
    pub events: Vec<Event>,
    pub exhausted: bool,
    nodes: usize,
    literal_numbers: bool,
}

impl Order {
    fn event(&mut self, position: Position, effects: Effects, read: Option<u64>, write: Option<u64>, conditional: bool) {
        if self.events.len() >= 8192 { self.exhausted = true; return; }
        self.events.push(Event { position, effects, read, write, conditional });
    }

    fn value(&mut self, value: &RValue, position: Position, conditional: bool, depth: usize, capture: &impl Fn(&RcLocal) -> bool) {
        self.nodes += 1;
        if self.exhausted || self.nodes > 4096 || depth >= 128 { self.exhausted = true; return; }
        match value {
            RValue::Local(local) => self.event(position, effects::intrinsic_with_literal_numbers(value, capture, self.literal_numbers), Some(local.stable_id()), None, conditional),
            RValue::Call(call) | RValue::Select(Select::Call(call)) => {
                self.value(&call.value, Position::Callee, conditional, depth + 1, capture);
                for (i, arg) in call.arguments.iter().enumerate() {
                    self.value(arg, Position::Argument(i), conditional, depth + 1, capture);
                    if self.exhausted { return; }
                }
                self.event(Position::Operation, Effects::DYNAMIC_CALL, None, None, conditional);
            }
            RValue::MethodCall(call) | RValue::Select(Select::MethodCall(call)) => {
                self.value(&call.value, Position::Receiver, conditional, depth + 1, capture);
                for (i, arg) in call.arguments.iter().enumerate() {
                    self.value(arg, Position::Argument(i), conditional, depth + 1, capture);
                    if self.exhausted { return; }
                }
                // Luau evaluates arguments before NAMECALL lookup. Dot-call
                // lookup instead belongs to the callee expression above.
                self.event(Position::Callee, Effects::DYNAMIC_CALL, None, None, conditional);
                self.event(Position::Operation, Effects::DYNAMIC_CALL, None, None, conditional);
            }
            RValue::Binary(binary) => {
                self.value(&binary.left, position, conditional, depth + 1, capture);
                let short = matches!(binary.operation, BinaryOperation::And | BinaryOperation::Or);
                self.value(&binary.right, position, conditional || short, depth + 1, capture);
                self.event(Position::Operation, effects::intrinsic_with_literal_numbers(value, capture, self.literal_numbers), None, None, conditional);
            }
            RValue::IfExpression(branch) => {
                self.value(&branch.condition, position, conditional, depth + 1, capture);
                self.value(&branch.then_value, position, true, depth + 1, capture);
                self.value(&branch.else_value, position, true, depth + 1, capture);
            }
            RValue::Closure(closure) => {
                closure.visit_local_reads(&mut |local| {
                    self.event(position, if capture(local) { Effects::CAPTURE_READ } else { Effects::default() }, Some(local.stable_id()), None, conditional);
                    !self.exhausted
                });
                if self.exhausted { return; }
                self.event(position, Effects::ALLOCATION, None, None, conditional);
            }
            RValue::Table(table) => {
                self.event(position, Effects::ALLOCATION, None, None, conditional);
                for (key, item) in &table.0 {
                    if let Some(key) = key { self.value(key, position, conditional, depth + 1, capture); }
                    self.value(item, position, conditional, depth + 1, capture);
                    // A private constructor store cannot call __newindex, but
                    // invalid keys can raise before the next field is evaluated.
                    if key.as_ref().is_some_and(|k| !crate::is_total_table_key(k)) {
                        self.event(Position::Operation, Effects::MAY_THROW, None, None, conditional);
                    }
                    if self.exhausted { return; }
                }
            }
            _ => {
                value.visit_rvalues(&mut |child| { self.value(child, position, conditional, depth + 1, capture); !self.exhausted });
                self.event(position, effects::intrinsic_with_literal_numbers(value, capture, self.literal_numbers), None, None, conditional);
            }
        }
    }
}

pub fn statement(statement: &Statement, capture: &impl Fn(&RcLocal) -> bool) -> Order {
    statement_with_registers(statement, capture, &|_| false)
}

/// As [`statement`], `register` telling the locals the statement's function
/// holds in registers: a store reads such a base or key when it runs, after
/// every value the statement assigns (`t.x = f()` reads `t` after `f`); an
/// upvalue or any other address is evaluated before them.
pub fn statement_with_registers(statement: &Statement, capture: &impl Fn(&RcLocal) -> bool,
    register: &impl Fn(&RcLocal) -> bool) -> Order {
    statement_with_literal_numbers(statement, capture, register, false)
}

fn statement_with_literal_numbers(statement: &Statement, capture: &impl Fn(&RcLocal) -> bool,
    register: &impl Fn(&RcLocal) -> bool, literal_numbers: bool) -> Order {
    let mut out = Order { literal_numbers, ..Default::default() };
    match statement {
        Statement::Assign(assign) => {
            let late = |value: &RValue| matches!(value, RValue::Local(local) if register(local));
            for (i, lhs) in assign.left.iter().enumerate() {
                if let LValue::Index(index) = lhs {
                    if !late(&index.left) { out.value(&index.left, Position::LhsBase(i), false, 0, capture); }
                    if !late(&index.right) { out.value(&index.right, Position::LhsKey(i), false, 0, capture); }
                }
            }
            for (i, rhs) in assign.right.iter().enumerate() { out.value(rhs, Position::Rhs(i), false, 0, capture); }
            // Other addresses precede all RHS evaluations; stores follow
            // them in order, each reading its register base and key first.
            // No replacement is attempted inside a store event.
            for (i, lhs) in assign.left.iter().enumerate() {
                if let LValue::Index(index) = lhs {
                    if late(&index.left) { out.value(&index.left, Position::LhsBase(i), false, 0, capture); }
                    if late(&index.right) { out.value(&index.right, Position::LhsKey(i), false, 0, capture); }
                }
                match lhs {
                    LValue::Local(local) => out.event(Position::Store(i), if capture(local) { Effects::CAPTURE_WRITE } else { Effects::default() }, None, Some(local.stable_id()), false),
                    _ => out.event(Position::Store(i), Effects::DYNAMIC_CALL, None, None, false),
                }
            }
        }
        Statement::Call(call) => {
            out.value(&call.value, Position::Callee, false, 0, capture);
            for (i, arg) in call.arguments.iter().enumerate() { out.value(arg, Position::Argument(i), false, 0, capture); }
            out.event(Position::Operation, Effects::DYNAMIC_CALL, None, None, false);
        }
        Statement::MethodCall(call) => {
            out.value(&call.value, Position::Receiver, false, 0, capture);
            for (i, arg) in call.arguments.iter().enumerate() { out.value(arg, Position::Argument(i), false, 0, capture); }
            out.event(Position::Callee, Effects::DYNAMIC_CALL, None, None, false);
            out.event(Position::Operation, Effects::DYNAMIC_CALL, None, None, false);
        }
        Statement::If(branch) => out.value(&branch.condition, Position::Value, false, 0, capture),
        Statement::Return(ret) => {
            for (i, value) in ret.values.iter().enumerate() { out.value(value, Position::Rhs(i), false, 0, capture); }
        }
        Statement::NumericFor(loop_) => {
            for (i, value) in [&loop_.initial, &loop_.limit, &loop_.step].into_iter().enumerate() {
                out.value(value, Position::Rhs(i), false, 0, capture);
            }
        }
        Statement::GenericFor(loop_) => {
            for (i, value) in loop_.right.iter().enumerate() { out.value(value, Position::Rhs(i), false, 0, capture); }
        }
        Statement::SetList(list) => {
            out.event(Position::LhsBase(0), if capture(&list.object_local) { Effects::CAPTURE_READ } else { Effects::default() }, Some(list.object_local.stable_id()), None, false);
            for (i, value) in list.values.iter().enumerate() { out.value(value, Position::Rhs(i), false, 0, capture); }
            if let Some(value) = &list.tail { out.value(value, Position::Rhs(list.values.len()), false, 0, capture); }
            out.event(Position::Store(0), Effects::DYNAMIC_CALL, None, None, false);
        }
        Statement::Empty(_) | Statement::Comment(_) => {}
        // Repeated evaluation and unstructured control require a region proof.
        _ => out.exhausted = true,
    }
    out
}

/// What [`reads_first`] knows of the body it reads.
pub(crate) struct Body<'a> {
    /// The locals the body's function holds in registers, which an operation
    /// reads when it runs; any other is an upvalue, fetched where it stands.
    pub registers: &'a dyn Fn(&RcLocal) -> bool,
    /// Reads no code can change: a stable local or a literal.
    pub unchanged: &'a dyn Fn(&RValue) -> bool,
}

impl Body<'_> {
    fn in_register(&self, local: &RcLocal) -> bool { (self.registers)(local) }
    fn unchanged(&self, value: &RValue) -> bool { (self.unchanged)(value) }
}

/// The single-local question [`LeadingReads`] answers for every parameter
/// at once, kept as its specification: checked against it in debug builds
/// and tests.
///
/// In Lua's evaluation order: `Some(true)` when the first observable event of
/// `value` is reading `local`, `Some(false)` when something observable (a
/// call, an index, an operator that may dispatch, a skippable operand) comes
/// first, `None` when `value` does nothing observable and never reads it.
/// Literals are not observable, nor reads `body.unchanged` says no code can
/// change (a stable local or a literal): a value computed just before
/// may run code, so any other read it would now precede decides. Unlike the
/// event order above, this answers one question cheaply: may a value computed
/// just before `value` move into that read? `register`: the value standing for
/// `local` is itself a register local, which an operation reads only when it
/// runs ([`late_operands`]); any other value is evaluated where it stands.
#[cfg(any(test, debug_assertions))]
pub(crate) fn reads_first(value: &RValue, local: &RcLocal, register: bool, body: &Body) -> Option<bool> {
    match value {
        RValue::Literal(_) => None,
        RValue::Local(read) if read == local => Some(true),
        // A read the code moved ahead cannot change may be passed over.
        RValue::Local(_) => (!body.unchanged(value)).then_some(false),
        _ if is_import_path(value) => (!body.unchanged(value)).then_some(false),
        RValue::Binary(binary) if matches!(binary.operation, BinaryOperation::And | BinaryOperation::Or) => {
            reads_first(&binary.left, local, register, body).or(Some(false))
        }
        RValue::IfExpression(select) => reads_first(&select.condition, local, register, body).or(Some(false)),
        RValue::Call(call) | RValue::Select(Select::Call(call)) => call_reads_first(call, local, register, body),
        RValue::MethodCall(call) | RValue::Select(Select::MethodCall(call)) => {
            method_call_reads_first(call, local, register, body)
        }
        // Luau hands a register local straight to an arithmetic or comparison
        // instruction and to GETTABLE: it is read when the operation runs,
        // after the other operands (`a * (b * 2)` runs `b * 2` before reading
        // `a`).
        _ if late_operands(value).is_some() => {
            late_operands_read_first(&late_operands(value).unwrap(), true, local, register, body)
        }
        // A constructor's SETTABLE reads a register key after the field's value.
        RValue::Table(table) if register => {
            let first = table.0.iter().find_map(|(key, item)| match key {
                Some(RValue::Local(read)) if read == local => reads_first(item, local, register, body).or(Some(true)),
                Some(key) => reads_first(key, local, register, body).or_else(|| reads_first(item, local, register, body)),
                None => reads_first(item, local, register, body),
            });
            first.or(Some(false))
        }
        _ => {
            let mut first = None;
            value.visit_rvalues(&mut |child| {
                first = reads_first(child, local, register, body);
                first.is_none()
            });
            first.or(Some(false))
        }
    }
}

/// [`reads_first`] of a call: its callee lookup may run before the arguments,
/// while a builtin (including a local alias) may borrow register arguments
/// until FASTCALL runs. A motion must be safe under both compilation choices.
#[cfg(any(test, debug_assertions))]
fn call_reads_first(call: &crate::Call, local: &RcLocal, register: bool, body: &Body) -> Option<bool> {
    reads_first(&call.value, local, register, body).or_else(|| {
        late_operands_read_first(&call.arguments.iter().collect::<Vec<_>>(), false, local, register, body)
    }).or(Some(false))
}

/// [`reads_first`] of a method call: NAMECALL reads a register receiver after
/// the arguments, statement or expression alike.
#[cfg(any(test, debug_assertions))]
fn method_call_reads_first(call: &crate::MethodCall, local: &RcLocal, register: bool, body: &Body) -> Option<bool> {
    if register && matches!(call.value.as_ref(), RValue::Local(read) if read == local) {
        return call.arguments.iter().find_map(|argument| reads_first(argument, local, register, body)).or(Some(true));
    }
    std::iter::once(&*call.value).chain(&call.arguments)
        .find_map(|value| reads_first(value, local, register, body)).or(Some(false))
}

/// [`reads_first`] of an operation reading its register-local operands when
/// it runs. `definite`: it surely does; otherwise only a register argument in
/// place of `local` counts as read late.
#[cfg(any(test, debug_assertions))]
fn late_operands_read_first(operands: &[&RValue], definite: bool, local: &RcLocal, register: bool,
    body: &Body) -> Option<bool> {
    let late = |operand: &RValue| match operand {
        RValue::Local(read) if read == local => register,
        RValue::Local(read) => definite && body.in_register(read),
        _ => false,
    };
    if let Some(first) = operands.iter().filter(|operand| !late(operand))
        .find_map(|operand| reads_first(operand, local, register, body))
    {
        return Some(first);
    }
    for operand in operands {
        match operand {
            RValue::Local(read) if read == local => return Some(true),
            RValue::Local(_) if !body.unchanged(operand) => return Some(false),
            _ => {}
        }
    }
    Some(false)
}

/// The operands of an operation that reads its register-local operands only
/// when it runs, in evaluation order: arithmetic and comparison, indexing, and
/// a call Luau may compile to a builtin's FASTCALL ([`fastcall_arguments`]).
pub fn late_operands(value: &RValue) -> Option<Vec<&RValue>> {
    match value {
        RValue::Binary(binary) if matches!(
            binary.operation,
            BinaryOperation::Add | BinaryOperation::Sub | BinaryOperation::Mul | BinaryOperation::Div
                | BinaryOperation::IDiv | BinaryOperation::Mod | BinaryOperation::Pow | BinaryOperation::Equal
                | BinaryOperation::NotEqual | BinaryOperation::LessThan | BinaryOperation::LessThanOrEqual
                | BinaryOperation::GreaterThan | BinaryOperation::GreaterThanOrEqual
        ) => Some(vec![&binary.left, &binary.right]),
        RValue::Index(index) => Some(vec![&index.left, &index.right]),
        RValue::Call(call) | RValue::Select(crate::Select::Call(call)) => {
            fastcall_arguments(call).map(|arguments| arguments.iter().collect())
        }
        _ => None,
    }
}

/// The arguments of a call Luau may compile to a builtin's FASTCALL1/2/3, which
/// takes a register-local argument as it is: a global path given one to three
/// arguments, the last giving one value. A last call or `...` passes as one
/// value only at -O2, to a fixed-arity numeric builtin (math, bit32, buffer,
/// vector, integer) or when it is a builtin call known to give one result.
/// Any other call copies its arguments into place in order.
fn fastcall_arguments(call: &crate::Call) -> Option<&[RValue]> {
    fn fixed_arity_library(path: &RValue) -> bool {
        match path {
            RValue::Index(index) => fixed_arity_library(&index.left),
            RValue::Global(global) => matches!(global.0.as_slice(), b"math" | b"bit32" | b"buffer" | b"vector" | b"integer"),
            _ => false,
        }
    }
    let arguments = call.arguments.as_slice();
    let direct = is_import_path(&call.value)
        && arguments.len() <= 3
        && match arguments.last() {
            Some(RValue::Call(last)) => is_import_path(&last.value) || fixed_arity_library(&call.value),
            Some(RValue::MethodCall(_) | RValue::VarArg(_)) => fixed_arity_library(&call.value),
            _ => true,
        };
    direct.then_some(arguments)
}

/// [`reads_first`] over a block: a statement that only binds locals to
/// unobservable values is passed over, any other statement decides.
#[cfg(any(test, debug_assertions))]
pub(crate) fn block_reads_first(stmts: &[Statement], local: &RcLocal, register: bool, body: &Body) -> bool {
    fn first_of<'a>(
        values: impl IntoIterator<Item = &'a RValue>,
        local: &RcLocal,
        register: bool,
        body: &Body,
    ) -> Option<bool> {
        values.into_iter().find_map(|value| reads_first(value, local, register, body))
    }
    for statement in stmts {
        let first = match statement {
            // Addresses evaluated where they stand, then the values, then the
            // register bases and keys SETTABLE reads (see `statement`).
            Statement::Assign(assign) => {
                let late = |address: &RValue| match address {
                    RValue::Local(read) if read == local => register,
                    RValue::Local(read) => body.in_register(read),
                    _ => false,
                };
                let addresses = || assign.left.iter().filter_map(LValue::as_index).flat_map(|index| [&*index.left, &*index.right]);
                let ordered = addresses().filter(|address| !late(address))
                    .chain(&assign.right)
                    .chain(addresses().filter(|address| late(address)));
                let first = first_of(ordered, local, register, body);
                // A store into a table or a global can run `__newindex`; one
                // into a cell the moved value may read changes what it reads.
                let stores_observably = assign.left.iter().any(|lhs| match lhs {
                    LValue::Local(stored) => !body.unchanged(&RValue::Local(stored.clone())),
                    _ => true,
                });
                if stores_observably { first.or(Some(false)) } else { first }
            }
            // The same order as the call as an expression (a register
            // receiver after the arguments, a FASTCALL argument when it runs).
            Statement::Call(call) => call_reads_first(call, local, register, body),
            Statement::MethodCall(call) => method_call_reads_first(call, local, register, body),
            Statement::If(branch) => reads_first(&branch.condition, local, register, body).or(Some(false)),
            // A loop's header values, in order, before it runs anything.
            Statement::While(node) => reads_first(&node.condition, local, register, body).or(Some(false)),
            Statement::NumericFor(node) => first_of([&node.initial, &node.limit, &node.step], local, register, body).or(Some(false)),
            Statement::GenericFor(node) => first_of(&node.right, local, register, body).or(Some(false)),
            Statement::Return(ret) => first_of(&ret.values, local, register, body).or(Some(false)),
            Statement::Empty(_) | Statement::Comment(_) => None,
            _ => Some(false),
        };
        if let Some(found) = first {
            return found;
        }
    }
    false
}

/// The parameters a helper body reads before its first observable event, in
/// the order it reads them: the ordered leading reads. Luau evaluates every
/// argument of an inlined call into a register, in parameter order, before
/// the body (`compileInlinedCall`); a site that evaluates each argument at
/// its parameter's one read instead keeps that order when those reads come
/// in parameter order with nothing observable before or between them. So the
/// arguments that may run code or change can all move back into the call
/// when they are a subsequence of these reads ([`LeadingReads::admits`]).
///
/// Computed once per helper, in one walk of its body per argument kind: an
/// argument evaluated where it stands, and a register local, which an
/// operation reads only when it runs ([`reads_first`]'s `register`).
#[derive(Clone, Default)]
pub(crate) struct LeadingReads {
    values: Vec<RcLocal>,
    registers: Vec<RcLocal>,
}

impl LeadingReads {
    /// `read_once`: the parameters the body reads exactly once; only those
    /// may stand for an argument evaluated at its read.
    pub(crate) fn new(stmts: &[Statement], params: &[RcLocal], read_once: impl Fn(&RcLocal) -> bool, body: &Body) -> Self {
        let walk = |register: bool| {
            let mut reads = Vec::new();
            block_leading_reads(stmts, &|local: &RcLocal| params.contains(local), register, body, &mut reads);
            // Each parameter's first read; a later one is never leading.
            let mut seen = Vec::with_capacity(reads.len());
            reads.retain(|param| !seen.contains(param) && { seen.push(param.clone()); true });
            reads.retain(|param| read_once(param));
            reads
        };
        let leading = Self { values: walk(false), registers: walk(true) };
        // A parameter leads exactly when it is the body's first read in the
        // single-local question; pinned so the two never drift apart. (A
        // parameter no code can change is passed over by both; one that may,
        // only possible with an exhausted census, is ordered more precisely
        // here.)
        #[cfg(debug_assertions)]
        if params.iter().all(|param| body.unchanged(&RValue::Local(param.clone()))) {
            for param in params.iter().filter(|param| read_once(param)) {
                for (register, list) in [(false, &leading.values), (true, &leading.registers)] {
                    debug_assert_eq!(list.contains(param), block_reads_first(stmts, param, register, body));
                }
            }
        }
        leading
    }

    /// Whether the arguments that may run code or change, given in parameter
    /// order with whether each is a register local, may be evaluated before
    /// the body: each is a leading read, read once, and they come in this
    /// order. All of one kind, as the two lists order reads differently.
    pub(crate) fn admits<'a>(&self, unstable: impl IntoIterator<Item = (&'a RcLocal, bool)>) -> bool {
        let mut kind = None;
        let mut next = 0;
        for (param, register) in unstable {
            if *kind.get_or_insert(register) != register {
                return false;
            }
            let list = if register { &self.registers } else { &self.values };
            match list[next..].iter().position(|read| read == param) {
                Some(at) => next += at + 1,
                None => return false,
            }
        }
        true
    }
}

/// [`reads_first`] for a set of locals at once: appends each read of one of
/// `params` to `reads`, in Lua's evaluation order, until the first
/// observable event, and returns whether `value` had none. The cases mirror
/// [`reads_first`] one for one (`LeadingReads::new` checks they agree).
fn leading_reads(value: &RValue, params: &dyn Fn(&RcLocal) -> bool, register: bool, body: &Body,
    reads: &mut Vec<RcLocal>) -> bool {
    match value {
        RValue::Literal(_) => true,
        RValue::Local(read) if params(read) => {
            reads.push(read.clone());
            body.unchanged(value)
        }
        RValue::Local(_) => body.unchanged(value),
        _ if is_import_path(value) => body.unchanged(value),
        RValue::Binary(binary) if matches!(binary.operation, BinaryOperation::And | BinaryOperation::Or) => {
            leading_reads(&binary.left, params, register, body, reads);
            false
        }
        RValue::IfExpression(select) => {
            leading_reads(&select.condition, params, register, body, reads);
            false
        }
        RValue::Call(call) | RValue::Select(Select::Call(call)) => call_leading_reads(call, params, register, body, reads),
        RValue::MethodCall(call) | RValue::Select(Select::MethodCall(call)) => {
            method_call_leading_reads(call, params, register, body, reads)
        }
        _ if late_operands(value).is_some() => {
            late_operands_leading_reads(&late_operands(value).unwrap(), true, params, register, body, reads)
        }
        RValue::Table(table) if register => {
            for (key, item) in &table.0 {
                let clear = match key {
                    Some(RValue::Local(read)) if params(read) => {
                        leading_reads(item, params, register, body, reads) && {
                            reads.push(read.clone());
                            body.unchanged(key.as_ref().unwrap())
                        }
                    }
                    Some(key) => leading_reads(key, params, register, body, reads)
                        && leading_reads(item, params, register, body, reads),
                    None => leading_reads(item, params, register, body, reads),
                };
                if !clear {
                    return false;
                }
            }
            false
        }
        _ => {
            value.visit_rvalues(&mut |child| leading_reads(child, params, register, body, reads));
            false
        }
    }
}

/// [`call_reads_first`] for a set of locals.
fn call_leading_reads(call: &crate::Call, params: &dyn Fn(&RcLocal) -> bool, register: bool, body: &Body,
    reads: &mut Vec<RcLocal>) -> bool {
    if leading_reads(&call.value, params, register, body, reads) {
        late_operands_leading_reads(&call.arguments.iter().collect::<Vec<_>>(), false, params, register, body, reads);
    }
    false
}

/// [`method_call_reads_first`] for a set of locals.
fn method_call_leading_reads(call: &crate::MethodCall, params: &dyn Fn(&RcLocal) -> bool, register: bool, body: &Body,
    reads: &mut Vec<RcLocal>) -> bool {
    if register && let RValue::Local(receiver) = call.value.as_ref() && params(receiver) {
        if call.arguments.iter().all(|argument| leading_reads(argument, params, register, body, reads)) {
            reads.push(receiver.clone());
        }
        return false;
    }
    std::iter::once(&*call.value).chain(&call.arguments).all(|value| leading_reads(value, params, register, body, reads));
    false
}

/// [`late_operands_read_first`] for a set of locals: the operands evaluated
/// where they stand first, then those read when the operation runs.
fn late_operands_leading_reads(operands: &[&RValue], definite: bool, params: &dyn Fn(&RcLocal) -> bool, register: bool,
    body: &Body, reads: &mut Vec<RcLocal>) -> bool {
    let late = |operand: &RValue| match operand {
        RValue::Local(read) if params(read) => register,
        RValue::Local(read) => definite && body.in_register(read),
        _ => false,
    };
    if !operands.iter().filter(|operand| !late(operand)).all(|operand| leading_reads(operand, params, register, body, reads)) {
        return false;
    }
    for operand in operands.iter().filter(|operand| late(operand)) {
        if let RValue::Local(read) = operand
            && params(read)
        {
            reads.push(read.clone());
        }
        if !body.unchanged(operand) {
            return false;
        }
    }
    false
}

/// [`block_reads_first`] for a set of locals.
fn block_leading_reads(stmts: &[Statement], params: &dyn Fn(&RcLocal) -> bool, register: bool, body: &Body,
    reads: &mut Vec<RcLocal>) {
    for statement in stmts {
        let clear = match statement {
            Statement::Assign(assign) => {
                let late = |address: &RValue| match address {
                    RValue::Local(read) if params(read) => register,
                    RValue::Local(read) => body.in_register(read),
                    _ => false,
                };
                let addresses = || assign.left.iter().filter_map(LValue::as_index).flat_map(|index| [&*index.left, &*index.right]);
                let clear = addresses().filter(|address| !late(address))
                    .chain(&assign.right)
                    .chain(addresses().filter(|address| late(address)))
                    .all(|value| leading_reads(value, params, register, body, reads));
                let stores_observably = assign.left.iter().any(|lhs| match lhs {
                    LValue::Local(stored) => !body.unchanged(&RValue::Local(stored.clone())),
                    _ => true,
                });
                clear && !stores_observably
            }
            Statement::Call(call) => call_leading_reads(call, params, register, body, reads),
            Statement::MethodCall(call) => method_call_leading_reads(call, params, register, body, reads),
            Statement::If(branch) => {
                leading_reads(&branch.condition, params, register, body, reads);
                false
            }
            Statement::While(node) => {
                leading_reads(&node.condition, params, register, body, reads);
                false
            }
            Statement::NumericFor(node) => {
                [&node.initial, &node.limit, &node.step].into_iter().all(|value| leading_reads(value, params, register, body, reads));
                false
            }
            Statement::GenericFor(node) => {
                node.right.iter().all(|value| leading_reads(value, params, register, body, reads));
                false
            }
            Statement::Return(ret) => {
                ret.values.iter().all(|value| leading_reads(value, params, register, body, reads));
                false
            }
            Statement::Empty(_) | Statement::Comment(_) => true,
            _ => false,
        };
        if !clear {
            return;
        }
    }
}

fn is_import_path(value: &RValue) -> bool {
    match value {
        RValue::Global(_) => true,
        RValue::Index(index) => {
            matches!(index.right.as_ref(), RValue::Literal(crate::Literal::String(_))) && is_import_path(&index.left)
        }
        _ => false,
    }
}

/// Forwarding a builtin import into a call can enable FASTCALL, which fetches
/// its fallback callee after the arguments. Keep an earlier callee snapshot when
/// argument evaluation can observe that lookup (including mutable captures).
fn import_callee_conflict_with_literal_numbers(statement: &Statement, local: &RcLocal, replacement: &RValue,
    capture: &impl Fn(&RcLocal) -> bool, literal_numbers: bool) -> bool {
    if !crate::preserve_builtin_calls::fast_builtin_path(replacement) { return false; }
    let call_conflicts = |call: &crate::Call| {
        matches!(&*call.value, RValue::Local(read) if read == local)
            && call.arguments.iter().any(|argument|
                effects::summarize_with_literal_numbers(argument, capture, literal_numbers).effects.has_order_dependency())
    };
    fn in_value(value: &RValue, conflicts: &impl Fn(&crate::Call) -> bool) -> bool {
        let here = match value {
            RValue::Call(call) | RValue::Select(Select::Call(call)) => conflicts(call),
            RValue::Closure(_) => return false,
            _ => false,
        };
        here || !value.visit_rvalues(&mut |child| !in_value(child, conflicts))
    }
    matches!(statement, Statement::Call(call) if call_conflicts(call))
        || !statement.visit_lvalues(&mut |lhs| lhs.visit_rvalues(&mut |value| !in_value(value, &call_conflicts)))
        || !statement.visit_rvalues(&mut |value| !in_value(value, &call_conflicts))
}

/// Can an earlier scalar initializer occupy this local's evaluation position?
/// The caller separately proves one use, scope, intervening statements and arity.
pub fn can_sink(statement_: &Statement, local: &RcLocal, replacement: &RValue, capture: &impl Fn(&RcLocal) -> bool) -> bool {
    let candidate = effects::summarize(replacement, capture);
    can_sink_with_summary(statement_, local, replacement, capture, &|_| false, candidate)
}

/// As `can_sink`, with a caller-owned guarantee that numeric literals retain
/// their literal spellings. No environment, key-error or capture proof is relaxed.
pub(crate) fn can_sink_with_literal_numbers(statement_: &Statement, local: &RcLocal, replacement: &RValue,
    capture: &impl Fn(&RcLocal) -> bool) -> bool {
    let candidate = effects::summarize_with_literal_numbers(replacement, capture, true);
    can_sink_with_summary_and_literal_numbers(statement_, local, replacement, capture, &|_| false, candidate, true)
}

/// A captured-cell snapshot can replace every direct read only when no earlier
/// operation can change that cell. Unlike `can_sink`, aliases may have multiple
/// reads in one statement. Nested control flow is checked by the caller.
/// `register`: the cell is a register of the statement's function, which Luau
/// reads where the instruction consuming it runs; an upvalue is fetched where
/// it stands.
pub fn can_reuse_capture(statement_: &Statement, local: &RcLocal, register: bool) -> bool {
    let order = statement_with_registers(statement_, &|_| false, &|read| register && read == local);
    if order.exhausted { return false; }
    // Read where its operation runs, the cell is read after every other
    // operand of it: `v + touch()` with `v` standing for the cell.
    if register && late_operand_conflict(statement_, local, &effects::may_write_capture) { return false; }
    let mut may_write = false;
    let mut found = false;
    for event in &order.events {
        if event.read == Some(local.stable_id()) {
            if may_write { return false; }
            found = true;
        }
        may_write |= event.effects.contains(Effects::CAPTURE_WRITE);
    }
    found
}

/// The supplied summary must describe the current candidate under caller-owned
/// runtime facts. Capture/write/conditional and destination order gates remain.
/// `register` tells the locals of the statement's function held in registers
/// ([`statement_with_registers`]); `local` is read where `replacement` is,
/// late only when that is a register too.
pub(crate) fn can_sink_with_summary(statement_: &Statement, local: &RcLocal, replacement: &RValue,
    capture: &impl Fn(&RcLocal) -> bool, register: &impl Fn(&RcLocal) -> bool, candidate: effects::Summary) -> bool {
    can_sink_with_summary_and_literal_numbers(statement_, local, replacement, capture, register, candidate, false)
}

fn can_sink_with_summary_and_literal_numbers(statement_: &Statement, local: &RcLocal, replacement: &RValue,
    capture: &impl Fn(&RcLocal) -> bool, register: &impl Fn(&RcLocal) -> bool, candidate: effects::Summary,
    literal_numbers: bool) -> bool {
    if import_callee_conflict_with_literal_numbers(statement_, local, replacement, capture, literal_numbers) { return false; }
    let replacement_register = matches!(replacement, RValue::Local(read) if register(read));
    let order = statement_with_literal_numbers(statement_, capture,
        &|read| if read == local { replacement_register } else { register(read) }, literal_numbers);
    if order.exhausted || candidate.exhausted { return false; }
    let reads = replacement.values_read();
    let mut found = false;
    for event in &order.events {
        if event.read == Some(local.stable_id()) {
            if found || (event.conditional && candidate.effects.has_order_dependency()) { return false; }
            found = true;
        } else if !found {
            if event.write.is_some_and(|id| reads.iter().any(|l| l.stable_id() == id)) { return false; }
            let effect_conflict = !candidate.effects.is_total_pure() && !event.effects.is_total_pure();
            let capture_conflict = (candidate.effects.contains(Effects::CAPTURE_WRITE) && event.effects.contains(Effects::CAPTURE_READ))
                || (candidate.effects.contains(Effects::CAPTURE_READ) && event.effects.contains(Effects::CAPTURE_WRITE));
            if effect_conflict || capture_conflict { return false; }
        }
    }
    // A local read sunk into an operand Luau reads only when its operation
    // runs happens after the operation's other operands, whichever side they
    // stand on: `local v = total; v + touch()` must not read `total` after
    // `touch` writes it.
    if found
        && matches!(replacement, RValue::Local(_))
        && candidate.effects.contains(Effects::CAPTURE_READ)
        && late_operand_conflict(statement_, local, &|operand| {
            effects::summarize_with_literal_numbers(operand, capture, literal_numbers).effects.contains(Effects::CAPTURE_WRITE)
        })
    {
        return false;
    }
    found
}

/// Whether `local`, standing where Luau hands a register local straight to the
/// instruction consuming it, is read there after a value `conflicts` holds
/// for. That instruction runs once the values around it are evaluated: an
/// operation of [`late_operands`] after its other operands, NAMECALL after
/// the arguments of a method call on `local`, a constructor's SETTABLE after
/// the value of the field `local` keys. A store address is the event order's
/// ([`statement_with_registers`], [`late_store_conflict`]). Closure bodies are
/// not entered. Calls conservatively include local aliases of builtins.
pub fn late_operand_conflict(statement: &Statement, local: &RcLocal, conflicts: &impl Fn(&RValue) -> bool) -> bool {
    let is_local = |value: &RValue| matches!(value, RValue::Local(read) if read == local);
    let at_statement = match statement {
        Statement::Call(call) => operands_conflict(call.arguments.iter(), &is_local, conflicts),
        Statement::MethodCall(call) => is_local(&call.value) && call.arguments.iter().any(conflicts),
        _ => false,
    };
    at_statement
        || !statement.visit_lvalues(&mut |lhs| lhs.visit_rvalues(&mut |value| !late_operand_conflict_in(value, &is_local, conflicts)))
        || !statement.visit_rvalues(&mut |value| !late_operand_conflict_in(value, &is_local, conflicts))
}

/// [`late_operand_conflict`] within one expression, `value` included.
pub fn value_late_operand_conflict(value: &RValue, local: &RcLocal, conflicts: &impl Fn(&RValue) -> bool) -> bool {
    late_operand_conflict_in(value, &|value: &RValue| matches!(value, RValue::Local(read) if read == local), conflicts)
}

fn late_operand_conflict_in(value: &RValue, is_local: &impl Fn(&RValue) -> bool, conflicts: &impl Fn(&RValue) -> bool) -> bool {
    let here = match value {
        // shortcut: any callee may alias a builtin; narrow only with binding provenance proving an ordinary CALL.
        RValue::Call(call) | RValue::Select(Select::Call(call)) => {
            operands_conflict(call.arguments.iter(), is_local, conflicts)
        }
        RValue::MethodCall(call) | RValue::Select(Select::MethodCall(call)) => {
            is_local(&call.value) && call.arguments.iter().any(conflicts)
        }
        RValue::Table(table) => table.0.iter().any(|(key, item)| key.as_ref().is_some_and(is_local) && conflicts(item)),
        RValue::Closure(_) => return false,
        _ => late_operands(value).is_some_and(|operands| operands_conflict(operands.into_iter(), is_local, conflicts)),
    };
    here || !value.visit_rvalues(&mut |child| !late_operand_conflict_in(child, is_local, conflicts))
}

/// Whether `local`, a register local standing as the base or key of a store,
/// is read after a value `conflicts` holds for: SETTABLE runs after every
/// other value of its assignment and after the stores before it, which may
/// run `__newindex` or replace the local ([`statement_with_registers`]).
pub fn late_store_conflict(statement: &Statement, local: &RcLocal, conflicts: &impl Fn(&RValue) -> bool) -> bool {
    let Statement::Assign(assign) = statement else { return false };
    let is_local = |value: &RValue| matches!(value, RValue::Local(read) if read == local);
    let addresses = || assign.left.iter().filter_map(LValue::as_index).flat_map(|index| [index.left.as_ref(), index.right.as_ref()]);
    addresses().any(is_local)
        && (assign.left.iter().filter(|lhs| !matches!(lhs, LValue::Local(_))).count() > 1
            || addresses().chain(&assign.right).any(|value| !is_local(value) && conflicts(value))
            || assign.left.iter().enumerate().any(|(position, lhs)|
                matches!(lhs, LValue::Index(index) if is_local(&index.left) || is_local(&index.right))
                    && assign.left[..position].iter().any(|prior| matches!(prior, LValue::Local(written) if written == local))))
}

#[test]
fn prior_local_store_conflicts_with_a_later_borrowed_address() {
    let cell = crate::RcLocal::default();
    let other = crate::RcLocal::default();
    let address: LValue = crate::Index::new(other.clone().into(), cell.clone().into()).into();
    for (left, conflict) in [
        (vec![cell.clone().into(), address.clone()], true),
        (vec![address.clone(), cell.clone().into()], false),
        (vec![other.clone().into(), address], false),
    ] {
        let statement = crate::Assign::new(left, vec![crate::Literal::Nil.into(), crate::Literal::Nil.into()]).into();
        assert_eq!(late_store_conflict(&statement, &cell, &effects::may_write_capture), conflict);
    }
}

/// Whether code reading `local` from an upvalue would see another value than
/// these statements reading it from their function's register: some
/// operation of theirs, nested control flow included (closure bodies run
/// elsewhere), reads the register `local` when it runs, after a value
/// `may_change` says may write it ([`late_operand_conflict`],
/// [`late_store_conflict`]). An upvalue is fetched (GETUPVAL) where it
/// stands, before that value.
pub fn region_late_read_conflict(stmts: &[Statement], local: &RcLocal, may_change: &impl Fn(&RValue) -> bool) -> bool {
    stmts.iter().any(|statement| {
        late_operand_conflict(statement, local, may_change)
            || late_store_conflict(statement, local, may_change)
            || match statement {
                Statement::If(node) => {
                    region_late_read_conflict(&node.then_block.lock().0, local, may_change)
                        || region_late_read_conflict(&node.else_block.lock().0, local, may_change)
                }
                Statement::While(node) => region_late_read_conflict(&node.block.lock().0, local, may_change),
                Statement::Repeat(node) => region_late_read_conflict(&node.block.lock().0, local, may_change),
                Statement::NumericFor(node) => region_late_read_conflict(&node.block.lock().0, local, may_change),
                Statement::GenericFor(node) => region_late_read_conflict(&node.block.lock().0, local, may_change),
                _ => false,
            }
    })
}

/// One of `operands` is `local` and another one `conflicts` holds for.
fn operands_conflict<'a>(operands: impl Iterator<Item = &'a RValue> + Clone, is_local: &impl Fn(&RValue) -> bool,
    conflicts: &impl Fn(&RValue) -> bool) -> bool {
    operands.clone().any(is_local) && operands.filter(|operand| !is_local(operand)).any(conflicts)
}

