//! Comments for the calls a de-inliner rebuilt. A rebuilt call carries its
//! `rebuilt` attribute instead of a marker statement, so later passes fold and
//! merge it like any other call. The formatter prints [`SITE_COMMENT`] at the
//! end of the line each such call starts on: the line its statement ends on
//! (a block statement's header line), or, when the statement goes on past
//! the call's first line (a trailing function or a hugged table argument),
//! that first line. One comment per line however many calls it holds, and
//! the exact number of rebuilt calls in the final tree on the helper's
//! definition line. One walk before emission finds the helpers' counts and
//! the statements holding calls, so emission only looks them up.

use std::rc::Rc;

use rustc_hash::{FxHashMap, FxHashSet};

use crate::{
    Block, Call, GenericFor, If, LValue, NumericFor, RValue, Select, Statement, Traverse, While,
    call_origins::Kind,
};

/// Ends every line that holds an equivalent call a de-inliner inferred. It
/// describes the call Tovek printed, not where the source called the helper.
pub(crate) const SITE_COMMENT: &str = "inferred equivalent call";

#[derive(Clone, Copy, Default)]
struct HelperCalls {
    calls: usize,
    arithmetic: usize,
}

/// What the walk found: inferred calls per helper binding, and the nodes
/// (by address; the tree does not move while it prints) whose own values
/// hold one, a block statement's header node for its header.
#[derive(Default)]
struct Census {
    helpers: FxHashMap<u64, HelperCalls>,
    sites: FxHashSet<usize>,
}

/// The inferred calls of a whole tree, found before emission (a helper's
/// definition prints before its calls), and where the site comment of the
/// statement printing now stands.
#[derive(Clone, Default)]
pub(crate) struct InferredCalls {
    census: Option<Rc<Census>>,
    site: Site,
}

/// Where the site comment of the statement printing now stands.
#[derive(Clone, Copy, Default)]
pub(crate) enum Site {
    /// The statement's own values hold no inferred call (or nothing tracks
    /// them: a layout preview, a rendered sub-expression).
    #[default]
    Off,
    /// They hold one, and every inferred call printed so far ends a
    /// commented line; `commented`: some comment is printed already.
    Armed { commented: bool },
    /// An inferred call printed since: the next line break ends its line
    /// with the comment, or the statement's end does.
    Pending,
}

impl InferredCalls {
    /// One walk over the tree, in the order it prints: an arm block two arms
    /// share prints, and counts, twice.
    pub(crate) fn count(block: &Block) -> Self {
        let mut census = Census::default();
        count_block(block, &mut census);
        Self { census: (!census.sites.is_empty()).then(|| Rc::new(census)), site: Site::Off }
    }

    /// The comment on the definition line of the helper bound to `helper`,
    /// when some inferred call names it.
    pub(crate) fn definition_comment(&self, helper: u64) -> Option<String> {
        let HelperCalls { calls, arithmetic } = *self.census.as_ref()?.helpers.get(&helper)?;
        let kind = if arithmetic == calls { "arithmetic " } else { "" };
        let plural = if calls == 1 { "" } else { "s" };
        Some(format!("{calls} equivalent {kind}call{plural} inferred from this helper"))
    }

    /// Whether the statement's own values (outside nested function bodies,
    /// whose calls end lines of their own) hold an inferred call.
    pub(crate) fn holds(&self, statement: &Statement) -> bool {
        self.holds_at(own_address(statement))
    }

    /// [`Self::holds`] for a block statement's header node.
    pub(crate) fn header_holds<T>(&self, header: &T) -> bool {
        self.holds_at(header as *const T as usize)
    }

    fn holds_at(&self, address: usize) -> bool {
        self.census.as_ref().is_some_and(|census| census.sites.contains(&address))
    }

    /// The same calls for a sub-expression rendered on its own (an
    /// interpolated string's argument): its text is spliced into the line,
    /// so no site comment may print inside it; the enclosing statement's
    /// end prints it.
    pub(crate) fn detached(&self) -> Self {
        Self { census: self.census.clone(), site: Site::Off }
    }

    /// A statement (or block header) starts printing; `holds`: its own
    /// values hold an inferred call. Returns the enclosing statement's state,
    /// for [`Self::leave`]: a statement inside a function body prints in the
    /// middle of the statement holding the function.
    pub(crate) fn enter(&mut self, holds: bool) -> Site {
        std::mem::replace(&mut self.site, if holds { Site::Armed { commented: false } } else { Site::Off })
    }

    /// An inferred call starts printing in the current statement.
    pub(crate) fn call_printed(&mut self) {
        if let Site::Armed { .. } = self.site {
            self.site = Site::Pending;
        }
    }

    /// A line break inside the current statement: whether the line it ends
    /// holds an inferred call still without its comment.
    pub(crate) fn line_ends(&mut self) -> bool {
        let pending = matches!(self.site, Site::Pending);
        if pending {
            self.site = Site::Armed { commented: true };
        }
        pending
    }

    /// The statement (or header) printed: whether its last line still needs
    /// the comment. Every statement holding an inferred call prints one, also
    /// when its calls printed through a path that does not report them.
    pub(crate) fn leave(&mut self, outer: Site) -> bool {
        let pending = matches!(self.site, Site::Pending | Site::Armed { commented: false });
        self.site = outer;
        pending
    }
}

/// The node a statement's site comment is looked up by: the header node of a
/// block statement (what `format_if` and friends receive), else the statement.
fn own_address(statement: &Statement) -> usize {
    match statement {
        Statement::If(r#if) => r#if as *const If as usize,
        Statement::While(r#while) => r#while as *const While as usize,
        Statement::NumericFor(numeric_for) => &**numeric_for as *const NumericFor as usize,
        Statement::GenericFor(generic_for) => generic_for as *const GenericFor as usize,
        _ => statement as *const Statement as usize,
    }
}

fn count_block(block: &Block, census: &mut Census) {
    for statement in block.iter() {
        let mut holds = matches!(statement, Statement::Call(call) if count_call(call, census));
        visit_own_values(statement, &mut |value| holds |= count_value(value, census));
        if holds {
            census.sites.insert(own_address(statement));
        }
        match statement {
            Statement::If(r#if) => {
                count_block(&r#if.then_block.lock(), census);
                count_block(&r#if.else_block.lock(), census);
            }
            Statement::While(r#while) => count_block(&r#while.block.lock(), census),
            Statement::Repeat(repeat) => count_block(&repeat.block.lock(), census),
            Statement::NumericFor(numeric_for) => count_block(&numeric_for.block.lock(), census),
            Statement::GenericFor(generic_for) => count_block(&generic_for.block.lock(), census),
            _ => {}
        }
    }
}

/// Counts the inferred calls in `value`; whether one sits outside nested
/// function bodies.
fn count_value(value: &RValue, census: &mut Census) -> bool {
    let mut holds = match value {
        RValue::Call(call) | RValue::Select(Select::Call(call)) => count_call(call, census),
        RValue::Closure(closure) => {
            count_block(&closure.function.lock().body, census);
            return false;
        }
        _ => false,
    };
    value.visit_rvalues(&mut |child| {
        holds |= count_value(child, census);
        true
    });
    holds
}

/// Counts `call` on its helper when inferred; whether it is.
fn count_call(call: &Call, census: &mut Census) -> bool {
    if !call.is_inferred() {
        return false;
    }
    if let RValue::Local(helper) = call.value.as_ref() {
        let entry = census.helpers.entry(helper.stable_id()).or_default();
        entry.calls += 1;
        entry.arithmetic += usize::from(call.rebuilt == Some(Kind::ArithmeticDeinline));
    }
    true
}

/// Visits the values a statement evaluates itself, outside its nested blocks:
/// a block statement's header values, an assignment's target addresses too.
fn visit_own_values<'a>(statement: &'a Statement, visit: &mut dyn FnMut(&'a RValue)) {
    statement.visit_rvalues(&mut |value| {
        visit(value);
        true
    });
    if let Statement::Assign(assign) = statement {
        for target in &assign.left {
            if let LValue::Index(index) = target {
                visit(&index.left);
                visit(&index.right);
            }
        }
    }
}

