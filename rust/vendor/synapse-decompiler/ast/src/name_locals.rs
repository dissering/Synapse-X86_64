#[cfg(test)]
use crate::inline_temps::{collect_closures_in_statement, collect_usage};
use itertools::Either;
use rustc_hash::{FxHashMap, FxHashSet};
use triomphe::Arc;

use crate::{
    inline_temps::{is_movable_single_value, Usage},
    Binary, BinaryOperation, Block, Call, Global, Index, LValue, Literal, Local, LocalRw, MethodCall,
    RValue, RcLocal, Select, Statement, Table, Traverse, UnaryOperation,
};

// Lua syntactic keywords. A generated name must never be one of these.
const RESERVED_KEYWORDS: &[&str] = &[
    "and", "break", "do", "else", "elseif", "end", "false", "for", "function", "goto", "if", "in",
    "local", "nil", "not", "or", "repeat", "return", "then", "true", "until", "while",
];

/// Stable identity of a local, based on the address of its backing allocation.
/// Using the address (instead of cloning the `Arc`) avoids inflating the
/// strong count, which `name_one` relies on to detect unused locals.
fn local_ptr(local: &RcLocal) -> usize {
    &*local.0 .0 as *const _ as usize
}

#[derive(Clone, Copy)]
enum IdentifierCase {
    LowerCamel,
    Pascal,
    Preserve,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
enum NameRole {
    Noun,
    Description,
    Callable,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
struct Hint {
    name: String,
    score: u8,
    role: NameRole,
}

/// Score of a name derived only from the parameter's bytecode type.
const TYPE_HINT_SCORE: u8 = 20;

/// Score of a name a local takes from the parameter it is passed to.
const ARGUMENT_HINT_SCORE: u8 = 30;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct NameLocalOptions {
    pub dont_reuse_var: bool,
    /// How vector constants will print; naming keeps that global free.
    pub vector_spelling: crate::materialize_vectors::VectorSpelling,
}

/// Turn an arbitrary hint string (a field name, service name, type name, ...)
/// into a valid local identifier, or `None` if it can't be used.
fn sanitize_with_case(raw: &str, case: IdentifierCase) -> Option<String> {
    let mut chars: Vec<char> = raw
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
        .collect();
    if chars.is_empty() {
        return None;
    }
    // Spelled on the sanitized identifier, so every character considered is
    // one we can actually emit (see `name_spelling::lower_camel_in_place`).
    match case {
        IdentifierCase::LowerCamel => crate::name_spelling::lower_camel_in_place(&mut chars),
        IdentifierCase::Pascal if chars[0].is_ascii_lowercase() => {
            chars[0] = chars[0].to_ascii_uppercase();
        }
        _ => {}
    }
    // identifiers can't start with a digit
    if chars[0].is_ascii_digit() {
        chars.insert(0, '_');
    }
    let name: String = chars.into_iter().collect();
    // `self` is rejected here (it is not a Lua keyword, so it is not in
    // RESERVED_KEYWORDS): a local accidentally named `self` (e.g. an
    // index/field hint on `t.self`, or a global named `self`) would trip
    // recover_methods' `block_mentions_self_name` guard and the formatter's
    // colon-method detection, silently suppressing legitimate `T:method()`
    // recovery (§2.8). `self` is only ever produced deliberately by
    // recover_methods, never by name inference.
    if name == "_" || name == "self" || RESERVED_KEYWORDS.contains(&name.as_str()) {
        return None;
    }
    Some(name)
}

/// A name derived from evidence (a field key, a child, a callee's noun):
/// lowerCamelCase, without the private `_` of the token it was read from. It
/// keeps the evidence's word even when that spells a builtin (`type`), so
/// names composed from it read right (`types`, `typeByName`); only the binding
/// that finally takes it reads the alternative (`kind`, see
/// [`crate::name_spelling::binding_spelling`]).
fn sanitize(raw: &str) -> Option<String> {
    sanitize_with_case(crate::name_spelling::strip_private(raw), IdentifierCase::LowerCamel)
}

/// A local that aliases a global (`local type = type`) is spelled exactly as
/// the global it holds, builtins included: the namers' reservations keep it
/// from capturing any read of the global itself.
fn sanitize_global(raw: &str) -> Option<String> {
    sanitize_with_case(raw, IdentifierCase::LowerCamel)
}

/// Roblox service/module locals in source are commonly PascalCase.
fn sanitize_pascal(raw: &str) -> Option<String> {
    sanitize_with_case(raw, IdentifierCase::Pascal)
}

fn sanitize_preserve(raw: &str) -> Option<String> {
    sanitize_with_case(raw, IdentifierCase::Preserve)
}

/// The param name derived from a field-store destination KEY (`obj.Key = param`)
/// or an attribute key (`obj:SetAttribute("Key", param)`) — both are a literal
/// source identifier naming the value written through them, so they share this
/// helper. Strips a leading `_` (private-field convention: `_balance` ->
/// `balance`) and a trailing type/index digit (`BackgroundColor3` ->
/// `backgroundColor`), and refuses keys no more informative than the honest
/// default `p`: a generic-content word, a single letter, or junk that fails
/// `sanitize`. NO singularization — `self.items = p` means `p` *is* the
/// collection, so `items` is the right name.
pub(crate) fn param_name_from_field_key(key: &str) -> Option<String> {
    // Keys that carry no more meaning than `p`. `name`/`text`/`parent`/etc. are
    // deliberately NOT here — a param written to `.Name`/`.Text` is genuinely a
    // name/text, which is more informative than `p`.
    const GENERIC_FIELD_KEYS: &[&str] = &[
        "value", "val", "v", "data", "item", "key", "index", "self", "type", "result", "arg", "n",
    ];
    let sanitized = sanitize_with_case(key.trim_start_matches('_'), IdentifierCase::LowerCamel)?;
    // Strip a trailing type/index digit exactly as `constructor_type_name` does
    // (`BackgroundColor3` -> `backgroundColor`, `Part0` -> `part`): kept, the
    // digit chains into a misleading doubly-numeric `backgroundColor33` once the
    // collision disambiguator appends its own counter. Only strip when a
    // multi-char stem survives, so an all-digit key keeps its sanitized form.
    let trimmed = sanitized.trim_end_matches(|c: char| c.is_ascii_digit());
    let name = if trimmed.len() >= 2 {
        trimmed.to_string()
    } else {
        sanitized
    };
    if name.len() < 2 || GENERIC_FIELD_KEYS.contains(&name.as_str()) {
        return None;
    }
    // A key spelling a builtin (`.Shared`, `.Error`) names its value as any
    // other derived name does: the binding reads the alternative.
    Some(name)
}

/// A stored signal connection, named after its event when the signal is one
/// (`part.Touched:Connect(..)` -> `touchedConnection`,
/// `humanoid:GetPropertyChangedSignal("Health"):Connect(..)` ->
/// `healthChangedConnection`).
fn connection_name(signal: &RValue) -> String {
    let event = match signal {
        RValue::Index(index) => index_key(index).map(str::to_string),
        RValue::MethodCall(call) | RValue::Select(Select::MethodCall(call))
            if matches!(call.method.as_str(), "GetPropertyChangedSignal" | "GetAttributeChangedSignal") =>
        {
            single_string_key(&call.arguments).map(|key| format!("{key}Changed"))
        }
        _ => None,
    };
    event
        .filter(|event| {
            event.starts_with(|c: char| c.is_ascii_alphabetic()) && event.chars().all(|c| c.is_ascii_alphanumeric())
        })
        .and_then(|event| sanitize(&format!("{}Connection", lower_first(&event))))
        .unwrap_or_else(|| "connection".to_string())
}

/// The one string literal among `arguments`, if exactly one.
fn single_string_key(arguments: &[RValue]) -> Option<&str> {
    let mut keys = arguments.iter().filter_map(string_literal);
    let key = keys.next()?;
    keys.next().is_none().then_some(key)
}

/// A string key read as a name: `"EmitDelay"` -> `emitDelay`,
/// `"Transparency_Duration"` -> `transparencyDuration`. Keys that name nothing
/// (`"Value"`) or are not identifiers (`"rbxassetid://1"`) give none.
fn key_name(key: &str) -> Option<String> {
    if !key.starts_with(|c: char| c.is_ascii_alphabetic())
        || !key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    {
        return None;
    }
    let screaming = key.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_');
    let joined: String = if screaming {
        key.to_string()
    } else {
        key.split('_')
            .filter(|part| !part.is_empty())
            .enumerate()
            .map(|(index, part)| if index == 0 { part.to_string() } else { capitalize_first(part) })
            .collect()
    };
    param_name_from_field_key(&joined)
}

/// A name derived from a "base" expression, e.g. the `Instance` in `Instance.new`
/// or the global in `require(...)`.
fn base_name_of(rvalue: &RValue) -> Option<String> {
    match rvalue {
        RValue::Global(global) => std::str::from_utf8(&global.0).ok().and_then(sanitize_global),
        RValue::Index(index) => index_hint(index),
        // require(script.Parent:WaitForChild("Notification")) -> "notification":
        // the module name lives in the trailing :WaitForChild/:FindFirstChild arg.
        RValue::MethodCall(method_call) | RValue::Select(Select::MethodCall(method_call)) => {
            method_call_hint(method_call)
        }
        _ => None,
    }
}

/// The module a `require` path names, spelled as the module is: source
/// binds `require(script.Signal)` to `Signal` and `require(script.nameOf)` to
/// `nameOf` (97% of public requires use the module name verbatim).
fn module_name_of(path: &RValue) -> Option<String> {
    let name = match path {
        RValue::Global(global) => std::str::from_utf8(&global.0).ok()?,
        RValue::Index(index) => match index.right.as_ref() {
            RValue::Literal(Literal::String(key)) => std::str::from_utf8(key).ok()?,
            _ => return None,
        },
        RValue::MethodCall(call) | RValue::Select(Select::MethodCall(call))
            if call.method.starts_with("FindFirst") || call.method.starts_with("WaitFor") =>
        {
            match call.arguments.first() {
                Some(RValue::Literal(Literal::String(arg))) => std::str::from_utf8(arg).ok()?,
                _ => return None,
            }
        }
        _ => return None,
    };
    sanitize_preserve(name)
}

/// Whether `value` reads a private field (`self._light`, also behind a
/// default: `self._light or fallback`) whose key spells `name` without its
/// `_`: the field's own spelling is then the binding's fallback when `name`
/// is taken (`crate::local::BindingRoles::private_stem`).
fn reads_private_field(value: &RValue, name: &str) -> bool {
    let value = match value {
        RValue::Binary(binary) if binary.operation == BinaryOperation::Or => &*binary.left,
        value => value,
    };
    let RValue::Index(index) = value else { return false };
    index_key(index).is_some_and(|key| {
        crate::name_spelling::strip_private(key).len() < key.len() && sanitize(key).as_deref() == Some(name)
    })
}

fn index_hint(index: &Index) -> Option<String> {
    if let RValue::Literal(Literal::String(key)) = &*index.right {
        let key = std::str::from_utf8(key).ok()?;
        // `local create = vector.create`: a bare constructor verb names its library too.
        if let (RValue::Global(library), "create" | "new") = (&*index.left, key)
            && let Ok(library) = std::str::from_utf8(&library.0)
        {
            return sanitize(&format!("{key}{}", capitalize_first(library)));
        }
        return sanitize(key);
    }
    None
}

fn call_hint(call: &Call) -> Option<String> {
    call_hint_of(&call.value, &call.arguments)
}

/// `call_hint` for a call of `callee`, which may stand in for the local alias
/// actually called (`assignment_hint`).
fn call_hint_of(callee: &RValue, arguments: &[RValue]) -> Option<String> {
    // require(script.Foo) -> "Foo"; require(script.Parent) -> "parentModule"
    // (the value is a module, not the parent Instance); require(<local>) ->
    // "module" (the path carries no name, the value is still a module).
    if let RValue::Global(global) = callee
        && global.0.as_slice() == b"require"
        && arguments.len() == 1
    {
        return match module_name_of(&arguments[0]) {
            Some(name) if name.eq_ignore_ascii_case("parent") => Some("parentModule".to_string()),
            Some(name) => Some(name),
            None => Some("module".to_string()),
        };
    }
    // A curried class factory (`scope:New("Frame") { ... }`) is still the class.
    if let RValue::MethodCall(inner) = callee
        && inner.method == "New"
        && let Some(RValue::Literal(Literal::String(arg))) = inner.arguments.first()
    {
        return std::str::from_utf8(arg).ok().and_then(sanitize);
    }
    // Fusion's `peek` is usually bound to a local (`local peek = Fusion.peek`);
    // it reads a state as transparently as the global does below.
    if let RValue::Local(local) = callee
        && arguments.len() == 1
        && local.0 .0.lock().0.as_deref() == Some("peek")
    {
        return rvalue_hint(&arguments[0]);
    }
    if let Some((namespace, member)) = static_callee_of(callee) {
        let argument_count = arguments.len();
        // A single-argument numeric/string/state transform is transparent for
        // naming: `math.floor(x.Y)` is still `y`, `peek(state.Key)` is `key`.
        if argument_count == 1
            && matches!(
                (namespace, member),
                (None, "peek")
                    | (Some("math"), "floor" | "ceil" | "round" | "abs" | "sqrt" | "rad" | "deg" | "sign")
                    | (Some("string"), "lower" | "upper")
                    | (Some("table"), "freeze")
            )
            && let Some(name) = rvalue_hint(&arguments[0])
        {
            return Some(name);
        }
        match (namespace, member) {
            (None, "typeof" | "type") if argument_count == 1 => {
                return Some("typeName".to_string());
            }
            (None, "getmetatable") => return Some("metatable".to_string()),
            (Some("coroutine"), "running" | "create" | "wrap")
            | (Some("task"), "spawn" | "defer" | "delay") => return Some("thread".to_string()),
            (Some("table"), "find") => return Some("index".to_string()),
            (Some("debug"), "traceback") => return Some("traceback".to_string()),
            (Some("vector"), "create") => return Some("vector".to_string()),
            (Some("buffer"), "create") => return Some("buf".to_string()),
            // Fusion scoping helpers always yield a scope.
            (_, "scoped" | "innerScope" | "deriveScope") => return Some("scope".to_string()),
            // A keyed getter reads the value stored under its key
            // (`config.get(instance, "EmitDelay", 0)` -> `emitDelay`).
            (Some(_), "get" | "Get") => {
                if let Some(name) = single_string_key(arguments).and_then(key_name) {
                    return Some(name);
                }
            }
            _ => {}
        }
        // A transform verb names its product (`utils.merge(a, b)` -> `merged`,
        // `table.clone(t)` -> `clone`). Library namespaces whose members are
        // plain operations (`math.max`) carry no such verb and fall through.
        if !matches!(namespace, Some("math" | "string" | "os" | "bit32" | "utf8" | "coroutine"))
            && let Some(result) = verb_result_name(member)
        {
            return Some(result.to_string());
        }
    }
    // A numeric/string coercion is transparent for naming: the wrapped value
    // names the local. `tonumber(afkConfig.PlaceId)` -> "placeId",
    // `tostring(inst:GetAttribute("OwnerId"))` -> "ownerId". Only a single
    // argument is recursed (a 2-arg `tonumber(v, 16)` base-conversion carries no
    // name and is left alone); a bare local/literal arg yields None. The local's
    // OWN RHS is a Call (this `tonumber(..)`), which is non-movable, so naming the
    // result is sound regardless of what the inner hint resolves to (it may be a
    // field/method name, or a Global name for `tonumber(SomeGlobal)`).
    if let RValue::Global(global) = callee
        && matches!(global.0.as_slice(), b"tonumber" | b"tostring")
        && arguments.len() == 1
    {
        return rvalue_hint(&arguments[0]);
    }
    // A bare time read is an instantaneous sample. The whole-tree usage pass
    // upgrades it to `lastTime` when it is later used as the subtraction base in
    // `os.clock() - local`; keeping the RHS-only fallback as `now` avoids calling
    // every unrelated clock sample a persistent timestamp.
    // The offset form (`os.clock() + delay`) is a `Binary` RHS that never reaches
    // `call_hint`, so it correctly stays unnamed (source names those
    // `deadline`/`elapsed`).
    if arguments.is_empty() {
        let is_time = match callee {
            RValue::Global(g) => g.0.as_slice() == b"tick",
            RValue::Index(index) => {
                global_name(&index.left) == Some("os")
                    && matches!(index_key(index), Some("clock") | Some("time"))
            }
            _ => false,
        };
        if is_time {
            return Some("now".to_string());
        }
    }
    // Constructor-style calls read as their type:
    //   Instance.new("Part") -> "part" ; Color3.new(...) / Color3.fromRGB(...) -> "color"
    if let RValue::Index(index) = callee
        && let RValue::Literal(Literal::String(method)) = &*index.right
    {
        let method = method.as_slice();
        if method == b"new" {
            if let Some(RValue::Literal(Literal::String(arg))) = arguments.first()
                && let Some(name) = std::str::from_utf8(arg).ok().and_then(sanitize)
            {
                return Some(name);
            }
            return constructor_type_name(&index.left);
        }
        // Alternate constructors (`Color3.fromRGB`, `Vector3.fromAxis`, ...) name
        // the local after the constructor type exactly as `.new` does. Their
        // arguments are scalars, so only the type-name fallback applies.
        if matches!(
            method,
            b"fromRGB" | b"fromHSV" | b"fromHex" | b"fromName" | b"fromAxis"
        ) || method.starts_with(b"from")
            || method.starts_with(b"From")
            || matches!(method, b"Angles" | b"lookAt" | b"lookAlong")
        {
            return constructor_type_name(&index.left);
        }
    }
    None
}

fn instance_constructor_hint(rvalue: &RValue) -> Option<String> {
    let (RValue::Call(call) | RValue::Select(Select::Call(call))) = rvalue else {
        return None;
    };
    let RValue::Index(callee) = &*call.value else {
        return None;
    };
    if global_name(&callee.left) != Some("Instance") || index_key(callee) != Some("new") {
        return None;
    }
    call.arguments
        .first()
        .and_then(string_literal)
        .and_then(sanitize)
}

fn is_instance_compatible_placeholder(rvalue: &RValue) -> bool {
    matches!(rvalue, RValue::Literal(Literal::Nil))
}

/// Whether `name`, the hint of `value`, is only the type a constructor call
/// builds (`Vector2.new(x, y)` -> `vector2`), not a name it was given
/// (`Instance.new("Part")` -> `part`).
fn is_constructor_type_name(value: &RValue, name: &str) -> bool {
    if let RValue::Call(call) | RValue::Select(Select::Call(call)) = value
        && let RValue::Index(index) = &*call.value
    {
        constructor_type_name(&index.left).as_deref() == Some(name)
    } else {
        false
    }
}

fn constructor_type_name(receiver: &RValue) -> Option<String> {
    // Vector dimensions distinguish types. Numeric stems already use `_2`
    // for collisions, so vector3 never becomes the misleading vector32.
    if matches!(global_name(receiver), Some("Vector2" | "Vector3")) {
        return base_name_of(receiver);
    }
    // `CFrame` lowercases to the conventional `cframe`, not `cFrame` (matches
    // the bytecode-type hint so the two never produce a `cFrame`/`cframe2` pair).
    if global_name(receiver) == Some("CFrame") {
        return Some("cframe".to_string());
    }
    let base = base_name_of(receiver)?;
    let trimmed = base.trim_end_matches(|c: char| c.is_ascii_digit());
    Some(if trimmed.is_empty() {
        base
    } else {
        trimmed.to_string()
    })
}

/// The descriptive stem of a boolean-predicate function name: `isGraphicsDisabled`
/// -> `GraphicsDisabled`, `hasOwner` -> `Owner`. Returns `None` unless the name
/// starts with a recognised predicate verb (`is`/`has`) *immediately followed by an
/// uppercase letter*, so non-predicates like `island`/`hasher`/`issue` and the bare
/// verbs `is`/`has` are left alone. The remainder is returned with its original case
/// for the caller to `sanitize` into lowerCamel (§2.7 Layer A). Only `is`/`has` are
/// recognised: they strip to a noun/adjective that reads as a boolean
/// (`graphicsDisabled`), whereas `can`/`should`/`will` would strip to an imperative
/// verb (`canEdit` -> `edit`) that reads worse than the default `v`, and have zero
/// corpus sites anyway.
fn strip_predicate_prefix(name: &str) -> Option<&str> {
    const PREDICATE_PREFIXES: &[&str] = &["is", "has"];
    for prefix in PREDICATE_PREFIXES {
        if let Some(rest) = name.strip_prefix(prefix)
            && rest.chars().next().is_some_and(|c| c.is_ascii_uppercase())
        {
            return Some(rest);
        }
    }
    None
}

/// The one local every `return` of a function body gives (`return roots`),
/// its nested functions aside; `None` where a return gives anything else.
fn only_returned_local(body: &Block) -> Option<RcLocal> {
    fn visit(block: &Block, found: &mut Option<RcLocal>) -> bool {
        block.0.iter().all(|statement| {
            let own = match statement {
                Statement::Return(ret) => match ret.values.as_slice() {
                    [RValue::Local(local)] => match found {
                        Some(other) => other == local,
                        None => {
                            *found = Some(local.clone());
                            true
                        }
                    },
                    _ => false,
                },
                _ => true,
            };
            own && match statement {
                Statement::If(branch) => visit(&branch.then_block.lock(), found) && visit(&branch.else_block.lock(), found),
                Statement::While(node) => visit(&node.block.lock(), found),
                Statement::Repeat(node) => visit(&node.block.lock(), found),
                Statement::NumericFor(node) => visit(&node.block.lock(), found),
                Statement::GenericFor(node) => visit(&node.block.lock(), found),
                _ => true,
            }
        })
    }
    let mut found = None;
    visit(body, &mut found).then_some(found).flatten()
}

/// The descriptive subject of a factory/getter function name: `getOwnPlot` ->
/// `OwnPlot`, `createButton` -> `Button`, `normalizeContentId` -> `ContentId`.
/// Returns `None` unless the name starts with an allow-listed verb *immediately
/// followed by an uppercase letter*, so non-verbs (`getter`, `island`) and bare
/// verbs (`get`) are left alone. The remainder keeps its original case for the
/// caller to `sanitize` into lowerCamel.
///
/// A compound factory verb (`getOrCreate`/`findOrCreate`/...) is stripped as a
/// *whole phrase* — `getOrCreateFXPart` -> `fXPart`, NOT `orCreateFXPart` (a
/// garbage identifier). The allow-list is deliberately small and ground-truth
/// verified: only verbs that strip to a noun reading as the produced value are
/// included. Notably `summarize` is excluded (`summarizeStatus` -> `status`
/// inverts a summary-of-status into a status), as are weak/ambiguous verbs
/// (`process`, `apply`, `use`, `handle`, `update`).
///
/// A stripped remainder whose leading PascalCase word is a preposition or
/// conjunction is REFUSED (`cloneFromNode` -> `FromNode` -> *refused*, keeps `v`;
/// `cloneAndPosition` -> `AndPosition` -> *refused*): such a name reads as a
/// qualifier ("from node", "and position"), not as the produced value, so it is
/// worse than the generic `vN`. Catches the verb+preposition+noun shape the
/// compound `getOr…`/`findOr…` rule does not.
pub(crate) fn strip_verb_prefix(name: &str) -> Option<&str> {
    // Accept a stripped remainder only if it is a noun-like PascalCase word — it
    // must be uppercase-led AND not begin with a connective word.
    fn noun_like(rest: &str) -> Option<&str> {
        if rest.chars().next().is_some_and(|c| c.is_ascii_uppercase())
            && !starts_with_connective(rest)
        {
            Some(rest)
        } else {
            None
        }
    }
    // Compound factory verbs first: strip the leading `getOr`/`findOr` AND the
    // following factory verb (`Create`/`Make`/...) so only the noun survives.
    // `getOrCreate` (no trailing noun) -> refused (the noun-tail check fails).
    const COMPOUND: &[&str] = &["getOr", "findOr", "getAnd", "findAnd"];
    const SECOND_VERBS: &[&str] = &["Create", "Make", "Build", "Get", "Find", "Spawn"];
    for compound in COMPOUND {
        if let Some(rest) = name.strip_prefix(compound)
            && rest.chars().next().is_some_and(|c| c.is_ascii_uppercase())
        {
            for verb in SECOND_VERBS {
                if let Some(tail) = rest.strip_prefix(verb) {
                    return noun_like(tail);
                }
            }
            return noun_like(rest);
        }
    }
    const VERBS: &[&str] = &[
        "get",
        "find",
        "create",
        "clone",
        "resolve",
        "ensure",
        "build",
        "make",
        "normalize",
    ];
    for verb in VERBS {
        if let Some(rest) = name.strip_prefix(verb)
            && rest.chars().next().is_some_and(|c| c.is_ascii_uppercase())
        {
            return noun_like(rest);
        }
    }
    None
}

/// Whether a PascalCase remainder begins with a preposition/conjunction word
/// (`FromNode` -> yes via `From`; `AndPosition` -> yes via `And`). Only the
/// *whole* leading word counts, so genuine nouns that merely start with those
/// letters are unaffected (`Information` != `In`, `Output` != `Out`,
/// `Inventory` != `In`). Used to refuse verb-strips that would read as a
/// qualifier instead of the produced value.
fn starts_with_connective(rest: &str) -> bool {
    const CONNECTIVES: &[&str] = &[
        "and", "or", "from", "to", "with", "by", "of", "in", "for", "on", "into", "out", "off",
        "via", "at", "as", "the", "a",
    ];
    let mut chars = rest.chars();
    let mut word = String::new();
    if let Some(first) = chars.next() {
        word.push(first.to_ascii_lowercase());
    }
    for c in chars {
        if c.is_ascii_uppercase() {
            break;
        }
        word.push(c);
    }
    CONNECTIVES.contains(&word.as_str())
}

fn method_call_hint(method_call: &MethodCall) -> Option<String> {
    let method = method_call.method.as_str();
    // Lookups carrying the name as a string argument:
    // obj:GetService("Players"), obj:FindFirstChild("Humanoid"), obj:WaitForChild("Remote")
    if method == "GetService"
        && let Some(RValue::Literal(Literal::String(arg))) = method_call.arguments.first()
    {
        return std::str::from_utf8(arg).ok().and_then(sanitize_pascal);
    }
    if (method.starts_with("FindFirst") || method.starts_with("WaitFor"))
        && let Some(RValue::Literal(Literal::String(arg))) = method_call.arguments.first()
    {
        return std::str::from_utf8(arg).ok().and_then(sanitize);
    }
    // The ATTRIBUTE KEY names the local (`inst:GetAttribute("OwnerId")` ->
    // "ownerId"), not the generic "attribute" the `Get`-prefix rule below would
    // otherwise yield. Must precede the `Get`-prefix strip. A dynamic-key
    // `:GetAttribute(var)` has no string literal, so it falls through to the
    // generic getter rule (-> "attribute"), unchanged.
    if method == "GetAttribute"
        && let Some(RValue::Literal(Literal::String(arg))) = method_call.arguments.first()
    {
        return std::str::from_utf8(arg).ok().and_then(sanitize);
    }
    // Result-of-method idioms with a fixed, near-universal source name. A stored
    // signal connection reads as `connection`, a played animation as `track`, a
    // cloned instance as `clone`. (Distinct from the existing event-callback
    // PARAM naming, which names the closure's arguments, not this result local.)
    match method {
        "Connect" | "Once" | "ConnectParallel" | "connect" => return Some(connection_name(&method_call.value)),
        "LoadAnimation" => return Some("track".to_string()),
        "Clone" => return Some("clone".to_string()),
        // A `:Raycast(...)` result is a `RaycastResult` regardless of the receiver
        // (Workspace/WorldRoot), so the type-accurate name is unconditional. Source
        // commonly names it `result`; `raycastResult` is the unambiguous, never-
        // misleading form (it *is* a RaycastResult) and avoids colliding with the
        // generic `result` minted by the pcall-tuple / loop-fill hints.
        "Raycast" => return Some("raycastResult".to_string()),
        _ => {}
    }
    // A keyed getter reads the value stored under its key
    // (`cache:Get("Coins")` -> `coins`).
    if matches!(method, "Get" | "get")
        && let Some(name) = single_string_key(&method_call.arguments).and_then(key_name)
    {
        return Some(name);
    }
    // Getter-style methods: obj:GetChildren() -> "children", obj:GetMouse() -> "mouse"
    if let Some(rest) = method.strip_prefix("Get")
        && !rest.is_empty()
    {
        return sanitize(rest);
    }
    // A class-name factory (`scope:New("Frame")`, Fusion's `New`) names its
    // result after the class exactly as `Instance.new("Frame")` does.
    if method == "New"
        && let Some(RValue::Literal(Literal::String(arg))) = method_call.arguments.first()
    {
        return std::str::from_utf8(arg).ok().and_then(sanitize);
    }
    // A relation lookup keyed by a literal source identifier
    // (`state:KeyOf(t, "InputType")`, `t:PropertyOf(x, "Size")`) is named after
    // that identifier, like `GetAttribute("Key")`.
    if (method.ends_with("Of") || method.ends_with("By"))
        && method.len() > 2
        && let Some(key) = first_string_argument(&method_call.arguments)
    {
        return sanitize(key);
    }
    // A case fold is transparent for naming: `name:lower()` is still the name.
    if matches!(method, "lower" | "upper") && method_call.arguments.is_empty() {
        return rvalue_hint(&method_call.value);
    }
    None
}

/// The instance-lookup `MethodCall` at the heart of a nil-guarded lookup, looking
/// through both the `and` guard and a trailing `... or default`:
///   `X and X:FindFirstChild("Name")`              -> the `:FindFirstChild` call
///   `X and X:FindFirstChild("Name") or default`   -> same
///   `X:FindFirstChild("Name") or fallback`        -> same (bare primary)
///
/// Luau emits these short-circuit forms pervasively: the `and` only nil-guards
/// `X`, and the local stores the *lookup result*, so it deserves the same name a
/// bare `X:FindFirstChild("Name")` gets. `and` names from its right operand (the
/// guarded access); `or` names from its left operand (the primary), never the
/// fallback. Returns `None` for anything that isn't such a lookup. Both naming
/// layers route through this one function so they can never drift apart.
fn binary_lookup_method_call(binary: &Binary) -> Option<&MethodCall> {
    match binary.operation {
        BinaryOperation::And => match &*binary.right {
            RValue::MethodCall(method_call) | RValue::Select(Select::MethodCall(method_call)) => {
                Some(method_call)
            }
            _ => None,
        },
        BinaryOperation::Or => match &*binary.left {
            RValue::Binary(inner) => binary_lookup_method_call(inner),
            RValue::MethodCall(method_call) | RValue::Select(Select::MethodCall(method_call)) => {
                Some(method_call)
            }
            _ => None,
        },
        _ => None,
    }
}

/// A dynamic child-name lookup cannot recover the concrete source name, but its
/// assigned result is still unambiguously a child Instance. Kept outside
/// [`rvalue_hint`] for two reasons: path expressions passed to `require` yield a
/// module export, not the child itself; and the generic `child` hypernym must use
/// a lower score than concrete body evidence such as `result:IsA("BasePart")`.
fn dynamic_child_lookup_rvalue_hint(rvalue: &RValue) -> Option<String> {
    fn lookup(rvalue: &RValue) -> Option<&MethodCall> {
        match rvalue {
            RValue::MethodCall(method_call) | RValue::Select(Select::MethodCall(method_call)) => {
                Some(method_call)
            }
            // `receiver and receiver:FindFirstChild(name)` only nil-guards the
            // receiver; the yielded truthy value is still the lookup result.
            RValue::Binary(binary) if binary.operation == BinaryOperation::And => {
                lookup(&binary.right)
            }
            // An `or nil` tail preserves the child-or-nil domain. Any other
            // fallback may change the value's type and must not inherit `child`.
            RValue::Binary(binary)
                if binary.operation == BinaryOperation::Or
                    && matches!(&*binary.right, RValue::Literal(Literal::Nil)) =>
            {
                lookup(&binary.left)
            }
            _ => None,
        }
    }

    let method_call = lookup(rvalue)?;
    (CHILD_LOOKUP_METHODS.contains(&method_call.method.as_str())
        && !method_call.arguments.is_empty()
        && method_call.arguments.first().and_then(string_literal).is_none())
    .then(|| "child".to_string())
}

/// Name a local after the operand its short-circuit expression *yields*: `A or B`
/// evaluates to its LEFT (primary) operand when truthy, `A and B` to its RIGHT
/// (guarded) operand. The chosen operand is named through the general
/// [`rvalue_hint`], so a field-access primary names uniformly
/// (`localPlayer.Character or localPlayer.CharacterAdded:Wait()` -> `character`),
/// a global names after the global, and a nested short-circuit chain recurses —
/// while the nil-guard `inst and inst:FindFirstChild("X")` keeps the method-call
/// name it always had (`rvalue_hint` routes the `MethodCall` operand through
/// `method_call_hint`, a strict superset of the old method-call-only behaviour).
///
/// `binary_lookup_method_call` above is intentionally kept: it is still used by
/// `guarded_lookup_qualified_hint`, which needs the `&MethodCall` itself to
/// parent-qualify a generic child lookup. Recursion terminates because each step
/// descends into a strictly smaller `Box<RValue>` subtree of a finite AST.
fn binary_value_hint(binary: &Binary) -> Option<String> {
    match binary.operation {
        BinaryOperation::Or => rvalue_hint(&binary.left),
        BinaryOperation::And => rvalue_hint(&binary.right),
        _ => None,
    }
}

/// The descriptive key of a boolean test's subject: a field access names after its
/// last key (`X.HideBaseParts` -> `HideBaseParts`), an attribute read after its
/// literal name (`X:GetAttribute("IsPlanted")` -> `IsPlanted`). Restricted to these
/// two shapes — a bare local / computed index `X[expr]` / arbitrary call carries no
/// reliable name.
fn boolean_subject_key(rvalue: &RValue) -> Option<&str> {
    match rvalue {
        RValue::Index(index) => index_key(index),
        RValue::MethodCall(method_call) | RValue::Select(Select::MethodCall(method_call))
            if method_call.method == "GetAttribute" =>
        {
            method_call.arguments.first().and_then(string_literal)
        }
        _ => None,
    }
}

fn bool_literal(rvalue: &RValue) -> Option<bool> {
    if let RValue::Literal(Literal::Boolean(b)) = rvalue {
        Some(*b)
    } else {
        None
    }
}

/// Name a local bound to a boolean field/attribute test (§2.7 Layer B):
/// `local v = X.Field == true` -> `field`, `local v = inst:GetAttribute("Planted")
/// == true` -> `planted`. A leading `_` (private marker) is dropped so `_isOpen`
/// reads as `isOpen`; the attribute key is NOT stem-stripped, so `IsPlanted` ->
/// `isPlanted` matches source.
///
/// Two soundness constraints, both essential to avoid a misleading name:
/// - The other operand must be a *boolean literal*, so `X.Field ~= nil` is excluded
///   by construction — its value is a boolean, not the field (source calls
///   `Parent ~= nil` `hadParent`, never `parent`).
/// - Only *positive-polarity* tests are named — `X == true` and `X ~= false`, where
///   the result tracks the field's truthiness. A negated test (`X == false`,
///   `X ~= true`) yields the OPPOSITE boolean, so naming after the field misleads
///   (source calls `IsFavorite ~= true` `newState`, not `isFavorite`).
fn boolean_compare_hint(rvalue: &RValue) -> Option<String> {
    let RValue::Binary(binary) = rvalue else {
        return None;
    };
    // `positive` is true for `==` (result == field-truthiness) and false for `~=`.
    let positive = match binary.operation {
        BinaryOperation::Equal => true,
        BinaryOperation::NotEqual => false,
        _ => return None,
    };
    // Exactly one operand must be a boolean literal; name after the other. (Corpus
    // always has the literal on the right; the left case is handled defensively.)
    let (subject, literal) = match (bool_literal(&binary.left), bool_literal(&binary.right)) {
        (None, Some(b)) => (&*binary.left, b),
        (Some(b), None) => (&*binary.right, b),
        _ => return None,
    };
    // Name only when the result equals the field's truthiness: `== true` / `~= false`.
    if positive != literal {
        return None;
    }
    sanitize(boolean_subject_key(subject)?.trim_start_matches('_'))
}

/// Lookup child names that carry little information on their own and, when several
/// siblings look one up, collide into `client`/`client2`. These get qualified with
/// the receiver's name (`plantedSeeds` + `Client` -> `plantedSeedsClient`). Kept
/// small and structural on purpose: a specific child (`PlantedSeeds`, `Humanoid`)
/// is informative alone and must stay bare.
fn is_generic_lookup_child(name: &str) -> bool {
    matches!(
        name,
        "client"
            | "server"
            | "main"
            | "frame"
            | "container"
            | "holder"
            | "wrapper"
            | "object"
            | "model"
            | "folder"
            | "root"
            | "gui"
            | "ui"
    )
}

/// A generated default name (`v`, `p`, `v2`, `p3`, ...). A receiver named only by
/// such a default is no better than the bare child, so qualification is refused.
fn is_default_name(name: &str) -> bool {
    let stem = name.trim_end_matches(|c: char| c.is_ascii_digit());
    stem == "v" || stem == "p"
}

fn is_generic_semantic_name(name: &str) -> bool {
    is_default_name(name)
        || matches!(
            name,
            "_" | "i" | "j" | "k" | "n" | "x" | "y" | "fn" | "key" | "value" | "values" | "item" | "result"
        )
}

fn is_constant_identifier(name: &str) -> bool {
    let mut has_letter = false;
    !name.is_empty()
        && name.chars().all(|character| {
            has_letter |= character.is_ascii_uppercase();
            character.is_ascii_uppercase() || character.is_ascii_digit() || character == '_'
        })
        && has_letter
}

fn capitalize_first(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(first) => first.to_ascii_uppercase().to_string() + chars.as_str(),
        None => String::new(),
    }
}

/// Whether `parent` already ends with `child` (case-insensitive), so qualifying
/// would only stutter — `clientModel` + `Model` -> `clientModelModel`, or the
/// degenerate `client` + `Client`. In that case the bare child name is kept.
fn name_ends_with_word(parent: &str, child: &str) -> bool {
    parent
        .to_ascii_lowercase()
        .ends_with(&child.to_ascii_lowercase())
}

/// Best-effort meaningful name for the value assigned to a local.
/// Score of the lowest-tier fallback that names a stored call result after
/// the callee's own noun-like name (`state:Computed(...)` -> `computed`).
const METHOD_NOUN_SCORE: u8 = 24;

/// The static callee of a call: `(None, "require")` for a global function,
/// `(Some("math"), "floor")` for a library function on a global namespace,
/// `(Some(""), "merge")` for a member of a non-global table (`utils.merge`).
/// A local or computed callee yields `None`.
/// Fusion's `use`/`peek`, spelled `use2`, `peek3`, ... in a nested scope.
pub(crate) fn is_state_reader(name: &str) -> bool {
    matches!(name.trim_end_matches(|c: char| c.is_ascii_digit()), "use" | "peek")
}

/// The value read from a state object named `state`: `textState` -> `text`,
/// `deviceScale` -> `currentDeviceScale`. A generic state name (`value`,
/// `computed`) says nothing about its value.
pub(crate) fn state_value_name(state: &str) -> Option<String> {
    let base = crate::name_spelling::strip_private(state.trim_end_matches(|c: char| c.is_ascii_digit()));
    if is_default_name(state)
        || is_generic_semantic_name(base)
        || matches!(base, "computed" | "fallback" | "output" | "object" | "child" | "length" | "update" | "state" | "scope")
    {
        return None;
    }
    if let Some(stem) = base.strip_suffix("State")
        && !stem.is_empty()
    {
        return sanitize(stem);
    }
    // A state already named for its current value (`currentServerTime`)
    // reads as the quantity itself, never `currentCurrentServerTime`.
    match base.strip_prefix("current") {
        Some(rest) if rest.starts_with(|c: char| c.is_ascii_uppercase()) => sanitize(rest),
        _ => sanitize(&format!("current{}", capitalize_first(base))),
    }
}

/// The callee a `local floor = math.floor` / `local innerScope =
/// Fusion.innerScope` / `local require = require` declaration binds, rebuilt
/// so a call through the alias reads as a call of the member itself. A local
/// namespace reads as an unknown one, as in `static_callee`.
fn alias_callee(value: &RValue) -> Option<RValue> {
    match value {
        RValue::Global(global) => Some(RValue::Global(Global::new(global.0.clone()))),
        RValue::Index(index) => {
            let key = index_key(index)?;
            let namespace = match &*index.left {
                RValue::Global(namespace) => namespace.0.clone(),
                RValue::Local(_) => Vec::new(),
                _ => return None,
            };
            let key = RValue::Literal(Literal::String(key.as_bytes().to_vec()));
            Some(RValue::Index(Index::new(RValue::Global(Global::new(namespace)), key)))
        }
        _ => None,
    }
}

fn static_callee(call: &Call) -> Option<(Option<&str>, &str)> {
    static_callee_of(&call.value)
}

fn static_callee_of(callee: &RValue) -> Option<(Option<&str>, &str)> {
    match callee {
        RValue::Global(global) => std::str::from_utf8(&global.0).ok().map(|name| (None, name)),
        RValue::Index(index) => {
            let member = index_key(index)?;
            let namespace = match &*index.left {
                RValue::Global(namespace) => std::str::from_utf8(&namespace.0).ok()?,
                _ => "",
            };
            Some((Some(namespace), member))
        }
        _ => None,
    }
}

/// What a function named like a type builds: `FrameClock` -> `frameClock`.
/// A leading verb or a trailing `New`/`Of` is dropped as for a camelCase
/// callee (`GetState` -> `state`, `PropertyOf` -> `property`). Only a
/// PascalCase name with a lowercase letter, so `PI`-style constants say
/// nothing.
pub(crate) fn type_call_name(callee: &str) -> Option<String> {
    if !callee.starts_with(|c: char| c.is_ascii_uppercase()) || !callee.contains(|c: char| c.is_ascii_lowercase()) {
        return None;
    }
    let lowered = lower_first(callee);
    let noun = strip_verb_prefix(&lowered).or_else(|| strip_predicate_prefix(&lowered)).unwrap_or(&lowered);
    let noun = ["New", "Of"]
        .iter()
        .find_map(|suffix| noun.strip_suffix(suffix).filter(|rest| rest.len() > 1))
        .unwrap_or(noun);
    sanitize(noun)
}

/// Lowercase-first copy of an identifier (`NextNumber` -> `nextNumber`).
fn lower_first(name: &str) -> String {
    let mut chars = name.chars();
    match chars.next() {
        Some(first) => first.to_ascii_lowercase().to_string() + chars.as_str(),
        None => String::new(),
    }
}

/// A transform verb whose call RESULT reads as a fixed noun: the past
/// participle for a value-producing transform (`merge(a, b)` -> `merged`,
/// `table.freeze(t)` -> `frozen`), the verb itself when it already names the
/// product (`clone`, `copy`, `hash`, `sum`). Case-insensitive on the first
/// letter so `:Lerp(...)` and `lerp(...)` agree. Only verbs whose participle
/// unambiguously denotes the produced value are listed.
fn verb_result_name(name: &str) -> Option<&'static str> {
    Some(match lower_first(name).as_str() {
        "merge" | "deepMerge" | "shallowMerge" => "merged",
        "clone" | "deepClone" | "shallowClone" => "clone",
        "copy" | "deepCopy" | "shallowCopy" => "copy",
        "sort" => "sorted",
        "filter" => "filtered",
        "map" => "mapped",
        "parse" => "parsed",
        "format" => "formatted",
        "load" => "loaded",
        "fetch" => "fetched",
        "split" => "parts",
        "join" | "concat" => "joined",
        "trim" => "trimmed",
        "round" => "rounded",
        "clamp" => "clamped",
        "lerp" => "lerped",
        "freeze" => "frozen",
        "reverse" => "reversed",
        "shuffle" => "shuffled",
        "flatten" => "flattened",
        "encode" => "encoded",
        "decode" => "decoded",
        "serialize" => "serialized",
        "deserialize" => "deserialized",
        "compress" => "compressed",
        "decompress" => "decompressed",
        "normalize" => "normalized",
        "resolve" => "resolved",
        "instantiate" => "instance",
        "wrap" => "wrapped",
        "unwrap" => "unwrapped",
        "hash" => "hash",
        "compute" => "computed",
        "calculate" => "calculated",
        "sum" => "sum",
        "count" => "count",
        "measure" => "measured",
        "sample" => "sample",
        "convert" => "converted",
        "scale" => "scaled",
        "rotate" => "rotated",
        "translate" => "translated",
        "transform" => "transformed",
        "interpolate" => "interpolated",
        "smooth" => "smoothed",
        "snap" => "snapped",
        "mix" => "mixed",
        "blend" => "blended",
        "invert" => "inverted",
        "escape" => "escaped",
        "unescape" => "unescaped",
        "pad" => "padded",
        "combine" => "combined",
        "reduce" => "reduced",
        "aggregate" => "aggregated",
        "extend" => "extended",
        "choose" => "chosen",
        "tween" => "tween",
        "spring" => "spring",
        "diff" => "diff",
        _ => return None,
    })
}

/// Bare action verbs (and string-library verbs) whose stored result must NOT
/// be named after them: `x:Fire()` does not produce "a fire", `t:Add(v)` not
/// "an add". Compared against the lowercase-first form of the method name.
fn is_action_verb(name: &str) -> bool {
    const VERBS: &[&str] = &[
        "invoke", "fire", "destroy", "set", "add", "remove", "update", "apply", "play", "stop",
        "pause", "resume", "wait", "connect", "disconnect", "clear", "reset", "save", "send",
        "emit", "register", "unregister", "bind", "unbind", "call", "run", "start", "init",
        "initialize", "push", "pop", "insert", "append", "prepend", "attach", "detach", "move",
        "show", "hide", "toggle", "enable", "disable", "cancel", "kick", "ban", "teleport",
        "print", "warn", "log", "sub", "gsub", "gmatch", "find", "rep", "byte", "len", "get",
        "put", "delete", "dispose", "cleanup", "clean", "close", "open", "notify", "dispatch",
        "trigger", "listen", "subscribe", "unsubscribe", "mount", "unmount", "refresh", "reload",
        "flush", "tick", "step", "advance", "execute", "exec", "perform", "do", "process",
        "handle", "on", "once", "await", "yield", "suspend", "throw", "raise", "error",
        "assert", "check", "verify", "test", "ensure", "require", "use", "try", "catch",
        "finally", "then", "defer", "delay", "schedule", "queue", "enqueue", "dequeue",
        "publish", "broadcast", "replicate", "sync", "animate", "change", "modify", "mutate",
        "configure", "setup", "install", "uninstall", "write", "read", "seek", "scan", "walk",
        "visit", "iterate", "loop", "repeat", "retry", "abort", "exit", "quit", "kill", "spawn",
        "respawn", "restore", "backup", "store", "focus", "blur", "select", "deselect",
        "highlight", "draw", "paint", "erase", "validate", "sanitize", "bump", "increment",
        "decrement", "accumulate", "watch", "observe", "poll", "ping", "post", "patch",
        "make", "create", "build", "new", "destruct", "construct", "release", "acquire",
        "lock", "unlock", "grant", "revoke", "give", "take", "drop", "pick", "equip",
        "unequip", "cast", "reject", "fulfill", "finish", "complete", "begin", "end", "peek",
        "seed", "activate", "deactivate", "trace", "debug", "prepare", "compose", "invalidate",
        "mark", "unmark", "tag", "untag", "swap", "exchange", "replace", "assign", "reconcile",
        "render", "draw", "consume", "produce", "emit", "collect", "gather", "dump", "seek",
    ];
    VERBS.contains(&name)
}

/// Verb prefixes stripped from a method name before its noun fallback
/// (`NextNumber` -> `number`, `ToObjectSpace` -> `objectSpace`,
/// `RequestData` -> `data`); the remainder must be a noun-like PascalCase
/// word exactly as in [`strip_verb_prefix`].
fn strip_method_verb_prefix(name: &str) -> Option<&str> {
    const VERBS: &[&str] = &[
        "next", "to", "compute", "calculate", "load", "fetch", "read", "parse", "render",
        "spawn", "generate", "request", "query", "select", "pick", "choose", "derive",
        "extract", "collect", "gather", "lookup", "search", "detect", "determine", "evaluate",
        "measure", "sample", "allocate", "register", "compose", "new", "open", "acquire",
        "obtain", "retrieve", "wrap", "as",
    ];
    for verb in VERBS {
        if let Some(rest) = name.strip_prefix(verb)
            && rest.chars().next().is_some_and(|c| c.is_ascii_uppercase())
            && !starts_with_connective(rest)
        {
            return Some(rest);
        }
    }
    None
}

// Query qualifiers describe how a result is found, not the result itself:
// `PlayerFromCharacter` -> `Player`, `PartOnRayWithIgnoreList` -> `Part`.
// Apply only to weak get/find result hints, with whole PascalCase word
// boundaries. Strong getter/key hints and recorded identifiers are untouched.
fn query_result_noun(name: &str) -> &str {
    for (index, character) in name.char_indices().skip(1) {
        if !character.is_ascii_uppercase() { continue; }
        for qualifier in ["From", "With", "By", "On"] {
            // A location alone is useful (`ClosestPointOnPath`). Only
            // discard `On` when the query also spells out a `With` filter.
            if qualifier == "On" && !name[index..].match_indices("With").any(|(offset, _)|
                name[index + offset + 4..].chars().next().is_some_and(|c| c.is_ascii_uppercase()))
            { continue; }
            if let Some(tail) = name[index..].strip_prefix(qualifier)
                && tail.chars().next().is_some_and(|c| c.is_ascii_uppercase())
                && index >= 3
            {
                return &name[..index];
            }
        }
    }
    name
}

/// What a call of a helper named `callee` gives back, read off its leading
/// verb: `loadTrack` -> `track`, `getOwnPlot` -> `ownPlot`, `findItemByName`
/// -> `item`. `None` without such a verb: a helper name that is itself a verb
/// (`fade`) names an action, not its result.
pub(crate) fn helper_result_noun(callee: &str) -> Option<String> {
    let lowered = lower_first(crate::name_spelling::strip_private(callee));
    let rest = strip_verb_prefix(&lowered).or_else(|| strip_method_verb_prefix(&lowered))?;
    let noun = if lowered.starts_with("get") || lowered.starts_with("find") { query_result_noun(rest) } else { rest };
    // An acronym left alone (`toCF` -> `CF`) would read as a constant.
    if noun.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit()) {
        return sanitize(&noun.to_ascii_lowercase());
    }
    sanitize(noun)
}

/// Lowest-tier fallback: a stored method/function result reads as the callee's
/// own name when that name is noun-like — `state:Computed(fn)` -> `computed`,
/// `rng:NextNumber(a, b)` -> `number`, `p:Length(x)` -> `length`,
/// `v:IsValid(x)` -> `valid`, `cf:ToObjectSpace(o)` -> `objectSpace`. Verb-led
/// names are stripped to their subject, transform verbs yield their result
/// participle, and bare action verbs are refused (their result is not "an
/// invoke"). Names starting with a connective (`andThen`, `OrElse`) are
/// refused too. The caller applies this only to a call RHS (non-movable, so
/// naming never suppresses an inline) and only when nothing better exists.
fn callee_noun_hint(name: &str) -> Option<String> {
    // A private member (`self:_getLogStats()`) names its result as the public
    // one would.
    let name = crate::name_spelling::strip_private(name);
    if name.is_empty() {
        return None;
    }
    if let Some(rest) = strip_predicate_prefix(name) {
        return sanitize(rest);
    }
    let lowered = lower_first(name);
    if let Some(rest) =
        strip_verb_prefix(&lowered).or_else(|| strip_method_verb_prefix(&lowered))
    {
        let noun = if lowered.starts_with("get") || lowered.starts_with("find") {
            query_result_noun(rest)
        } else { rest };
        return sanitize(noun);
    }
    if let Some(result) = verb_result_name(name) {
        return Some(result.to_string());
    }
    // `InvokeSelf`/`fireAll`: the leading camel word is the verb.
    let leading_word: String = lowered
        .chars()
        .take_while(|c| !c.is_ascii_uppercase())
        .collect();
    if is_action_verb(&lowered)
        || is_action_verb(&leading_word)
        || starts_with_connective(name)
        || name.len() < 3
    {
        return None;
    }
    // A trailing `Of`/`By` names a relation, not the value (`KeyOf` with a
    // literal argument is handled by `method_call_hint`; a bare `ChildOf`
    // reads as the noun `child`).
    let trimmed = name
        .strip_suffix("Of")
        .or_else(|| name.strip_suffix("By"))
        .unwrap_or(name);
    if trimmed.is_empty() {
        return None;
    }
    sanitize(trimmed)
}

/// The first string literal among a call's arguments, looking one level into
/// a single-string table (`{ "DisplayName" }`).
fn first_string_argument(arguments: &[RValue]) -> Option<&str> {
    arguments.iter().find_map(|argument| match argument {
        RValue::Literal(Literal::String(_)) => string_literal(argument),
        RValue::Table(table) if table.0.len() == 1 => {
            let (key, value) = &table.0[0];
            key.is_none().then(|| string_literal(value)).flatten()
        }
        _ => None,
    })
}

pub(crate) fn rvalue_hint(rvalue: &RValue) -> Option<String> {
    match rvalue {
        RValue::Index(index) => index_hint(index),
        RValue::Call(call) | RValue::Select(Select::Call(call)) => call_hint(call),
        RValue::MethodCall(method_call) | RValue::Select(Select::MethodCall(method_call)) => {
            method_call_hint(method_call)
        }
        RValue::Global(global) => std::str::from_utf8(&global.0).ok().and_then(sanitize_global),
        // A short-circuit value expression is named after the operand it yields:
        // `A or B` -> A (primary), `A and B` -> B (guarded). So the nil-guard
        // `folder and folder:FindFirstChild("Client")` is named after its lookup,
        // and `localPlayer.Character or localPlayer.CharacterAdded:Wait()` after
        // its primary field (`character`).
        RValue::Binary(binary) => binary_value_hint(binary),
        // Luau bytecode keeps a debug name for each function (e.g. the name a
        // `local function isGroundHit` was defined with). The lifter stores it in
        // `Function::name`; prefer it so a closure-valued local reads as its real
        // name instead of a generic `fn`. Falls back to `fn` when absent
        // (anonymous closures) or unusable.
        RValue::Closure(closure) => closure
            .function
            .lock()
            .name
            .as_deref()
            .and_then(sanitize)
            .or_else(|| Some("fn".to_string())),
        _ => None,
    }
}

fn assignment_hint(rvalue: &RValue, aliases: &FxHashMap<usize, RValue>) -> Option<String> {
    rvalue_hint(rvalue).or_else(|| {
        let (RValue::Call(call) | RValue::Select(Select::Call(call))) = rvalue else { return None; };
        let RValue::Local(local) = &*call.value else { return None; };
        call_hint_of(aliases.get(&local_ptr(local))?, &call.arguments)
    })
}

// A transform result such as `serialized` describes a value; it does not
// identify the noun a collection contains. Keep that distinction through local
// hints and collection consensus, rather than banning suffixes on source names.
fn rvalue_name_role(value: &RValue, name: &str, depth: usize) -> NameRole {
    if depth >= 32 { return NameRole::Description; }
    let (member, arguments) = match value {
        RValue::Call(call) | RValue::Select(Select::Call(call)) =>
            (static_callee(call).map(|(_, member)| member), call.arguments.as_slice()),
        RValue::MethodCall(call) | RValue::Select(Select::MethodCall(call)) =>
            (Some(call.method.as_str()), call.arguments.as_slice()),
        RValue::Closure(_) => return NameRole::Callable,
        RValue::Binary(binary) => {
            let source = match binary.operation {
                BinaryOperation::Or => &binary.left,
                BinaryOperation::And => &binary.right,
                _ => return NameRole::Description,
            };
            return rvalue_name_role(source, name, depth + 1);
        }
        _ => return NameRole::Noun,
    };
    if member.and_then(verb_result_name) == Some(name)
        && !matches!(name, "clone" | "copy" | "parts" | "hash" | "sum" | "count" | "sample")
    {
        return NameRole::Description;
    }
    if let [argument] = arguments
        && rvalue_hint(argument).as_deref() == Some(name)
    {
        return rvalue_name_role(argument, name, depth + 1);
    }
    NameRole::Noun
}

fn string_literal(rvalue: &RValue) -> Option<&str> {
    if let RValue::Literal(Literal::String(bytes)) = rvalue {
        std::str::from_utf8(bytes).ok()
    } else {
        None
    }
}

fn index_key(index: &Index) -> Option<&str> {
    string_literal(&index.right)
}

fn global_name(rvalue: &RValue) -> Option<&str> {
    if let RValue::Global(global) = rvalue {
        std::str::from_utf8(&global.0).ok()
    } else {
        None
    }
}

fn class_name_hint(class_name: &str) -> Option<String> {
    match class_name {
        "BasePart" | "Part" | "MeshPart" | "UnionOperation" => Some("part".to_string()),
        "Script" | "LocalScript" => Some("script".to_string()),
        "GuiObject" => Some("guiObject".to_string()),
        "GuiButton" | "TextButton" | "ImageButton" => Some("button".to_string()),
        "TextLabel" => Some("label".to_string()),
        "ImageLabel" => Some("image".to_string()),
        "ParticleEmitter" => Some("emitter".to_string()),
        "PointLight" | "SpotLight" | "SurfaceLight" => Some("light".to_string()),
        "RemoteEvent" => Some("remoteEvent".to_string()),
        "RemoteFunction" => Some("remoteFunction".to_string()),
        other => sanitize(other),
    }
}

fn class_hint_family(class_name: &str) -> String {
    match class_name {
        "BasePart" | "Part" | "MeshPart" | "UnionOperation" => "part".to_string(),
        "Script" | "LocalScript" | "ModuleScript" | "BaseScript" => "script".to_string(),
        "ParticleEmitter" | "Beam" | "Trail" => "effect".to_string(),
        "GuiObject" | "GuiButton" | "TextButton" | "ImageButton" | "Frame" | "ScrollingFrame"
        | "TextLabel" | "ImageLabel" => "guiObject".to_string(),
        "PointLight" | "SpotLight" | "SurfaceLight" => "light".to_string(),
        other => other.to_string(),
    }
}

fn table_value_name(value: &RValue) -> Option<&str> {
    match value {
        RValue::Index(index) => index_key(index),
        RValue::MethodCall(method_call) | RValue::Select(Select::MethodCall(method_call))
            if method_call.method == "GetService"
                || method_call.method.starts_with("FindFirst")
                || method_call.method.starts_with("WaitFor") =>
        {
            method_call.arguments.first().and_then(string_literal)
        }
        _ => None,
    }
}

fn table_collection_hint(table: &Table) -> Option<String> {
    let field_names = table
        .0
        .iter()
        .filter_map(|(key, value)| {
            if key.is_some() {
                return None;
            }
            table_value_name(value)
        })
        .collect::<Vec<_>>();

    if field_names.len() < 2 {
        return None;
    }

    let known_target_folder_count = field_names
        .iter()
        .filter(|name| {
            matches!(
                name.to_ascii_lowercase().as_str(),
                "npcs"
                    | "debris"
                    | "animals"
                    | "characters"
                    | "farm"
                    | "farms"
                    | "plots"
                    | "plants"
                    | "clouds"
                    | "folders"
            )
        })
        .count();

    if known_target_folder_count >= 2 {
        return Some("TargetFolders".to_string());
    }

    if field_names
        .iter()
        .any(|name| name.to_ascii_lowercase().contains("folder"))
    {
        return Some("Folders".to_string());
    }

    None
}

/// A table of required modules (`{ Stroke = require(package.Components.Base.
/// Stroke), ... }`) is named after the deepest plural folder they all live in
/// (`components`), or `modules`.
pub(crate) fn module_table_hint(table: &Table) -> Option<String> {
    let mut common: Option<Vec<&str>> = None;
    for (_, value) in &table.0 {
        let (RValue::Call(call) | RValue::Select(Select::Call(call))) = value else {
            return None;
        };
        let (RValue::Global(callee), [path]) = (call.value.as_ref(), call.arguments.as_slice()) else {
            return None;
        };
        if callee.0 != b"require" {
            return None;
        }
        // The folders above the module, outermost first.
        let mut folders = Vec::new();
        let mut node = path;
        while let RValue::Index(index) = node {
            match index_key(index) {
                Some(key) => folders.push(key),
                None => folders.clear(),
            }
            node = &index.left;
        }
        folders.reverse();
        folders.pop();
        common = Some(match common {
            None => folders,
            Some(mut prefix) => {
                let shared = prefix.iter().zip(&folders).take_while(|(a, b)| a == b).count();
                prefix.truncate(shared);
                prefix
            }
        });
    }
    let plural = |folder: &&str| {
        folder.len() > 3
            && folder.ends_with('s')
            && !folder.ends_with("ss")
            && folder.chars().all(|c| c.is_ascii_alphabetic())
    };
    match common?.into_iter().rev().find(plural) {
        Some(folder) => sanitize(&lower_first(folder)),
        None => Some("modules".to_string()),
    }
}

fn strip_script_suffixes(mut name: &str) -> &str {
    loop {
        let Some((stem, suffix)) = name.rsplit_once('.') else {
            return name;
        };
        match suffix.to_ascii_lowercase().as_str() {
            "lua" | "luau" | "client" | "server" | "module" => name = stem,
            _ => return name,
        }
    }
}

/// Complete script-name input to source naming; cache keys must use this same projection.
pub fn script_module_hint(script_name: &str) -> Option<String> {
    let trimmed = script_name.trim();
    if trimmed.is_empty() {
        return None;
    }

    let mut parts = trimmed
        .split(['\\', '/'])
        .filter(|part| !part.trim().is_empty())
        .flat_map(|part| {
            let stripped = strip_script_suffixes(part.trim()).trim();
            stripped
                .split('.')
                .filter(|part| !part.trim().is_empty())
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    let mut stem = parts.pop().unwrap_or(trimmed).trim();

    if stem.eq_ignore_ascii_case("init") {
        stem = parts
            .pop()
            .map(|part| strip_script_suffixes(part.trim()).trim())
            .unwrap_or("");
    }

    if stem.is_empty()
        || matches!(
            stem.to_ascii_lowercase().as_str(),
            "init" | "client" | "server" | "script" | "localscript" | "modulescript"
        )
    {
        return None;
    }

    let compound = stem
        .split(|character: char| !character.is_ascii_alphanumeric())
        .filter(|part| !part.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            let Some(first) = chars.next() else {
                return String::new();
            };
            first.to_ascii_uppercase().to_string() + chars.as_str()
        })
        .collect::<String>();
    sanitize_pascal(&compound)
}

fn state_name_from_setter(setter: &str) -> Option<String> {
    let rest = setter.strip_prefix("set")?;
    if rest.is_empty() || !rest.as_bytes()[0].is_ascii_uppercase() {
        return None;
    }
    sanitize(rest)
}

fn setter_name_for_state(state: &str) -> Option<String> {
    let mut chars = state.chars();
    let first = chars.next()?;
    let mut setter = String::from("set");
    setter.push(first.to_ascii_uppercase());
    setter.extend(chars);
    sanitize_preserve(&setter)
}

fn callable_static_name(rvalue: &RValue) -> Option<&str> {
    match rvalue {
        RValue::Global(global) => std::str::from_utf8(&global.0).ok(),
        RValue::Index(index) => index_key(index),
        _ => None,
    }
}

fn protected_call_result_hint(rvalue: &RValue) -> Option<String> {
    let RValue::Index(index) = rvalue else {
        return None;
    };
    let key = index_key(index)?;
    let getter_name = key
        .strip_prefix("Get")
        .or_else(|| key.strip_prefix("Find"))
        .filter(|rest| !rest.is_empty())?;
    sanitize(getter_name)
}

// Naming can see a saved iterator without moving its lookup past the argument.
fn iterator_global<'a>(rvalue: &'a RValue, aliases: &'a FxHashMap<usize, RValue>) -> Option<&'a [u8]> {
    let callee = match rvalue {
        RValue::Local(local) => aliases.get(&local_ptr(local))?,
        callee => callee,
    };
    match callee {
        RValue::Global(global) => Some(global.0.as_slice()),
        _ => None,
    }
}

/// Names for the variables of a generic `for`, inferred from the iterator.
fn iterator_names(right: &[RValue], aliases: &FxHashMap<usize, RValue>) -> Option<Vec<&'static str>> {
    fn generator_global<'a>(rvalue: &'a RValue, aliases: &'a FxHashMap<usize, RValue>) -> Option<&'a [u8]> {
        match rvalue {
            RValue::Global(_) | RValue::Local(_) => iterator_global(rvalue, aliases),
            RValue::Call(call) | RValue::Select(Select::Call(call)) => {
                generator_global(&call.value, aliases)
            }
            _ => None,
        }
    }
    fn generator_method<'a>(rvalue: &'a RValue, aliases: &FxHashMap<usize, RValue>) -> Option<&'a str> {
        match rvalue {
            RValue::MethodCall(method_call) | RValue::Select(Select::MethodCall(method_call)) => {
                Some(method_call.method.as_str())
            }
            RValue::Call(call) | RValue::Select(Select::Call(call))
                if generator_global(&call.value, aliases)
                    .is_some_and(|name| name == b"ipairs" || name == b"pairs") =>
            {
                call.arguments.first().and_then(|argument| generator_method(argument, aliases))
            }
            RValue::Call(call) | RValue::Select(Select::Call(call)) => {
                generator_method(&call.value, aliases)
            }
            _ => None,
        }
    }
    for rvalue in right {
        if let Some(method) = generator_method(rvalue, aliases) {
            match method {
                "GetChildren" => return Some(vec!["i", "child"]),
                "GetDescendants" => return Some(vec!["i", "descendant"]),
                _ => {}
            }
        }
        if let Some(name) = generator_global(rvalue, aliases) {
            if name == b"ipairs" {
                return Some(vec!["i", "v"]);
            }
            if name == b"pairs" || name == b"next" {
                return Some(vec!["k", "v"]);
            }
        }
    }
    None
}

const IRREGULAR_PLURALS: &[(&str, &str)] = &[
    ("children", "child"), ("people", "person"), ("indices", "index"),
    ("vertices", "vertex"), ("matrices", "matrix"), ("analyses", "analysis"),
    ("crises", "crisis"), ("theses", "thesis"), ("diagnoses", "diagnosis"),
    ("hypotheses", "hypothesis"), ("parentheses", "parenthesis"),
    ("feet", "foot"), ("teeth", "tooth"), ("mice", "mouse"), ("geese", "goose"),
];

/// Singular form of a (presumed) plural collection identifier, used to name a
/// generic-for element variable after the collection it iterates
/// (`crops` -> `crop`, `MAIL_BODY_KEYS`/`keys` -> `key`). Returns `None` when the
/// word is not a clear plural so the caller falls back to the default iterator
/// name rather than inventing a non-word (`status` -> never `statu`).
fn singularize(name: &str) -> Option<String> {
    // Non-ASCII identifiers can't be cleanly singularized, and the byte slicing
    // below assumes 1 byte == 1 char — guarding here keeps it panic-safe.
    if !name.is_ascii() {
        return None;
    }
    let lower = name.to_ascii_lowercase();
    if let Some((_, singular)) = IRREGULAR_PLURALS.iter().find(|(plural, _)| *plural == lower) {
        return Some((*singular).to_string());
    }
    // Words that LOOK plural (end in `s`) but aren't, or whose singular our rules
    // would mangle into a non-word (Latin irregulars, `consonant+ie+s`). Refusing
    // them falls back to the default iterator name rather than inventing junk.
    const NON_PLURAL: &[&str] = &[
        // singular nouns ending in s/is/us/ss
        "status",
        "data",
        "address",
        "class",
        "process",
        "bonus",
        "physics",
        "analysis",
        "axis",
        "props",
        "series",
        "species",
        "news",
        "progress",
        "pass",
        "mass",
        "boss",
        "loss",
        "glass",
        "lens",
        "gas",
        "basis",
        "access",
        "success",
        "focus",
        "bias",
        "canvas",
        "radius",
        "virus",
        "index",
        "this",
        "kudos",
        // Ambiguous: axes can mean axe or axis; bases can mean base or basis.
        "axes",
        "bases",
        // singular ends in `ie`, so `ies`->`y` is wrong (movie -> "movy")
        "movies",
        "cookies",
        "zombies",
        "rookies",
        "newbies",
        "selfies",
        "calories",
        "brownies",
    ];
    if NON_PLURAL.contains(&lower.as_str()) {
        return None;
    }

    let n = name.len();
    let bytes = name.as_bytes();
    let singular = if let Some(stem) = name.strip_suffix("ies") {
        // entries -> entry, but only `consonant + ies` and a stem >= 3 chars
        // (rejects ties/dies/lies/pies and the like).
        let prev = stem.chars().last();
        if stem.len() < 3 || prev.is_some_and(|c| "aeiou".contains(c.to_ascii_lowercase())) {
            return None;
        }
        format!("{}y", stem)
    } else if lower.ends_with("ses")
        || lower.ends_with("xes")
        || lower.ends_with("zes")
        || lower.ends_with("ches")
        || lower.ends_with("shes")
    {
        // boxes -> box, matches -> match.
        name[..n - 2].to_string()
    } else if lower.ends_with("oes") {
        // heroes->hero needs drop-`es` but shoes->shoe needs drop-`s`; ambiguous,
        // so refuse rather than risk a non-word.
        return None;
    } else if name.ends_with('s') {
        // crops -> crop, lines -> line, markers -> marker. Reject `ss`/`is`/`us`,
        // which are almost never plural markers (address, axis, bonus, ...).
        if n < 2 {
            return None;
        }
        let prev = bytes[n - 2].to_ascii_lowercase();
        if prev == b's' || prev == b'i' || prev == b'u' {
            return None;
        }
        name[..n - 1].to_string()
    } else {
        return None;
    };

    if singular.eq_ignore_ascii_case(name) || singular.len() < 2 {
        return None;
    }
    sanitize(&singular)
}

/// The name of one element of a collection named `collection`: its
/// singular (`parts` -> `part`), what a map by a key holds (`modulesByName`
/// -> `module`, `zoneIdToZoneObj` -> `zoneObj`), or the noun a container
/// word follows (`pointList` -> `point`).
fn element_name(collection: &str) -> Option<String> {
    if let Some(singular) = singularize(collection) {
        return Some(singular);
    }
    let base = collection.trim_end_matches(|c: char| c.is_ascii_digit());
    // A camel-case word boundary at `at`: an upper-case letter after a lower-case one.
    let boundary = |at: usize| {
        at > 0
            && base.as_bytes().get(at).is_some_and(u8::is_ascii_uppercase)
            && base.as_bytes()[at - 1].is_ascii_lowercase()
    };
    if let Some(at) = base.find("By").filter(|&at| boundary(at) && base.as_bytes().get(at + 2).is_some_and(u8::is_ascii_uppercase)) {
        return element_name(&base[..at]);
    }
    if let Some(at) = base.find("To").filter(|&at| boundary(at) && base.as_bytes().get(at + 2).is_some_and(u8::is_ascii_uppercase))
        && ["Id", "Name", "Key", "Index"].iter().any(|key| base[..at].ends_with(key))
    {
        let target = &base[at + 2..];
        return sanitize(&format!("{}{}", target[..1].to_ascii_lowercase(), &target[1..]));
    }
    for suffix in ["List", "Array", "Map", "Dict", "Lookup", "Registry"] {
        if let Some(stem) = base.strip_suffix(suffix)
            && boundary(stem.len())
        {
            return singularize(stem).or_else(|| sanitize(stem));
        }
    }
    None
}

/// A collection named for being one alone (`list`, `array2`): its element
/// is an `item`, a name any usage evidence outranks.
fn bare_collection(name: &str) -> bool {
    matches!(name.trim_end_matches(|c: char| c.is_ascii_digit()), "list" | "List" | "array" | "Array")
}

fn pluralize(name: &str) -> Option<String> {
    if !name.is_ascii() || name.is_empty() {
        return None;
    }
    if matches!(name, "children" | "people" | "data") {
        return Some(name.to_string());
    }
    if singularize(name).is_some() {
        return Some(name.to_string());
    }
    if name == "visible" {
        return Some("visibility".to_string());
    }
    if let Some(stem) = name.strip_suffix("Entry") {
        return Some(format!("{stem}Entries"));
    }
    if let Some((plural, _)) = IRREGULAR_PLURALS.iter().find(|(_, singular)| *singular == name) {
        return Some((*plural).to_string());
    }
    let bytes = name.as_bytes();
    if name.ends_with('y')
        && bytes.len() >= 2
        && !matches!(
            bytes[bytes.len() - 2].to_ascii_lowercase(),
            b'a' | b'e' | b'i' | b'o' | b'u'
        )
    {
        return Some(format!("{}ies", &name[..name.len() - 1]));
    }
    if name.ends_with('s')
        || name.ends_with('x')
        || name.ends_with('z')
        || name.ends_with("ch")
        || name.ends_with("sh")
    {
        return Some(format!("{name}es"));
    }
    Some(format!("{name}s"))
}

/// `pairs(x)`/`ipairs(x)`/`next(x)` -> `x`; anything else is returned unchanged.
/// Used to look through a generic-for iterator wrapper at the real collection.
fn unwrap_iter_arg<'a>(rvalue: &'a RValue, aliases: &FxHashMap<usize, RValue>) -> &'a RValue {
    if let RValue::Call(call) | RValue::Select(Select::Call(call)) = rvalue
        && let Some(global) = iterator_global(&call.value, aliases)
        && matches!(global, b"pairs" | b"ipairs" | b"next")
        && let Some(arg) = call.arguments.first()
    {
        return arg;
    }
    rvalue
}

/// `react.createElement(...)` / `React.createElement(...)` / `e(...)` where `e`
/// is a local aliased to `*.createElement`. The React element constructor is the
/// signal that a filled table is a `children` map and a function is a component.
fn is_create_element_call(rvalue: &RValue, aliases: &FxHashSet<usize>) -> bool {
    let call = match rvalue {
        RValue::Call(call) | RValue::Select(Select::Call(call)) => call,
        _ => return false,
    };
    match &*call.value {
        RValue::Index(index) => index_key(index) == Some("createElement"),
        RValue::Global(global) => global.0.as_slice() == b"createElement",
        RValue::Local(local) => aliases.contains(&local_ptr(local)),
        _ => false,
    }
}

/// `react.useRef(...)` / `React.useRef(...)` / `Roact.createRef()`.
fn is_use_ref_call(rvalue: &RValue) -> bool {
    let call = match rvalue {
        RValue::Call(call) | RValue::Select(Select::Call(call)) => call,
        _ => return false,
    };
    match &*call.value {
        RValue::Index(index) => matches!(index_key(index), Some("useRef") | Some("createRef")),
        RValue::Global(global) => matches!(global.0.as_slice(), b"useRef" | b"createRef"),
        _ => false,
    }
}

/// `onClose`, `onActivated`, `setVisible`, ... — a React callback/handler prop
/// key. The name itself is the source string, so a local stored under such a key
/// can safely take that name.
fn is_callback_key(key: &str) -> bool {
    ["on", "set"].iter().any(|prefix| {
        key.strip_prefix(prefix)
            .and_then(|rest| rest.chars().next())
            .is_some_and(|c| c.is_ascii_uppercase())
    })
}

/// Does an rvalue (not descending into closures) contain a `createElement` call?
fn rvalue_contains_create_element(rvalue: &RValue, aliases: &FxHashSet<usize>) -> bool {
    is_create_element_call(rvalue, aliases)
        || !rvalue.visit_rvalues(&mut |child| !rvalue_contains_create_element(child, aliases))
}

/// Does a function body render a React element (call `createElement` in its own
/// body, excluding nested closures)? Marks the enclosing function as a component,
/// which gates the `props` parameter heuristic.
fn uses_create_element(block: &Block, aliases: &FxHashSet<usize>) -> bool {
    block.0.iter().any(|statement| {
        !statement.visit_rvalues(&mut |rvalue| !rvalue_contains_create_element(rvalue, aliases))
            || match statement {
                Statement::If(r#if) => {
                    uses_create_element(&r#if.then_block.lock(), aliases)
                        || uses_create_element(&r#if.else_block.lock(), aliases)
                }
                Statement::While(r#while) => uses_create_element(&r#while.block.lock(), aliases),
                Statement::Repeat(repeat) => uses_create_element(&repeat.block.lock(), aliases),
                Statement::NumericFor(numeric_for) => {
                    uses_create_element(&numeric_for.block.lock(), aliases)
                }
                Statement::GenericFor(generic_for) => {
                    uses_create_element(&generic_for.block.lock(), aliases)
                }
                _ => false,
            }
    })
}

/// Locals carrying an OOP "class" signal: the 2nd argument of
/// `setmetatable(_, X)`, or the receiver of a
/// colon method-call `X:method(...)`. The `collect` table-arm combines this with
/// an empty-table declaration `local X = {}` to name the class table `class`.
///
/// Each signal alone is too broad (every instance is colon-called), so the
/// empty-table-decl gate is what makes the pair sound: a bare `{}` that is later
/// used as a metatable or colon-invoked can only be a class/object table.
#[cfg(test)]
fn collect_class_signals(block: &mut Block, out: &mut FxHashSet<usize>) {
    fn note_setmetatable(call: &Call, out: &mut FxHashSet<usize>) {
        if global_name(&call.value) == Some("setmetatable")
            && let Some(RValue::Local(meta)) = call.arguments.get(1)
        {
            out.insert(local_ptr(meta));
        }
    }
    fn note_colon_receiver(method_call: &MethodCall, out: &mut FxHashSet<usize>) {
        if let RValue::Local(receiver) = &*method_call.value {
            out.insert(local_ptr(receiver));
        }
    }

    for statement in &mut block.0 {
        // Nested rvalues: `setmetatable(_, X)` calls and colon-calls `X:m()`.
        let mut functions = Vec::new();
        statement.post_traverse_values(&mut |value| -> Option<()> {
            match value {
                Either::Right(RValue::Closure(closure)) => {
                    functions.push(closure.function.clone());
                }
                Either::Right(RValue::Call(call))
                | Either::Right(RValue::Select(Select::Call(call))) => note_setmetatable(call, out),
                Either::Right(RValue::MethodCall(method_call))
                | Either::Right(RValue::Select(Select::MethodCall(method_call))) => {
                    note_colon_receiver(method_call, out)
                }
                _ => {}
            }
            None
        });
        // Top-level call / method-call statements are not exposed above.
        match &*statement {
            Statement::Call(call) => note_setmetatable(call, out),
            Statement::MethodCall(method_call) => note_colon_receiver(method_call, out),
            _ => {}
        }

        for function in functions {
            collect_class_signals(&mut function.lock().body, out);
        }
        match &*statement {
            Statement::If(r#if) => {
                collect_class_signals(&mut r#if.then_block.lock(), out);
                collect_class_signals(&mut r#if.else_block.lock(), out);
            }
            Statement::While(r#while) => collect_class_signals(&mut r#while.block.lock(), out),
            Statement::Repeat(repeat) => collect_class_signals(&mut repeat.block.lock(), out),
            Statement::NumericFor(numeric_for) => {
                collect_class_signals(&mut numeric_for.block.lock(), out)
            }
            Statement::GenericFor(generic_for) => {
                collect_class_signals(&mut generic_for.block.lock(), out)
            }
            _ => {}
        }
    }
}

/// Locals declared as `local x = <something>.createElement`, so a later `x(...)`
/// can be recognised as a React element constructor.
#[cfg(test)]
fn collect_create_element_aliases(block: &mut Block, aliases: &mut FxHashSet<usize>) {
    for statement in &mut block.0 {
        if let Statement::Assign(assign) = &*statement
            && assign.prefix
        {
            for (lvalue, rvalue) in assign.left.iter().zip(assign.right.iter()) {
                if let Some(local) = lvalue.as_local()
                    && let RValue::Index(index) = rvalue
                    && index_key(index) == Some("createElement")
                {
                    aliases.insert(local_ptr(local));
                }
            }
        }

        let mut functions = Vec::new();
        statement.post_traverse_values(&mut |value| -> Option<()> {
            if let Either::Right(RValue::Closure(closure)) = value {
                functions.push(closure.function.clone());
            }
            None
        });
        for function in functions {
            collect_create_element_aliases(&mut function.lock().body, aliases);
        }
        match &*statement {
            Statement::If(r#if) => {
                collect_create_element_aliases(&mut r#if.then_block.lock(), aliases);
                collect_create_element_aliases(&mut r#if.else_block.lock(), aliases);
            }
            Statement::While(r#while) => {
                collect_create_element_aliases(&mut r#while.block.lock(), aliases)
            }
            Statement::Repeat(repeat) => {
                collect_create_element_aliases(&mut repeat.block.lock(), aliases)
            }
            Statement::NumericFor(numeric_for) => {
                collect_create_element_aliases(&mut numeric_for.block.lock(), aliases)
            }
            Statement::GenericFor(generic_for) => {
                collect_create_element_aliases(&mut generic_for.block.lock(), aliases)
            }
            _ => {}
        }
    }
}

/// Per-local usage facts gathered in one whole-tree pass before naming, so the
/// scoring heuristics (props/children/result/ref/callback/iterator) can consult
/// complete information regardless of statement order.
#[derive(Default, Clone)]
#[cfg_attr(test, derive(Debug, PartialEq, Eq))]
struct LocalUsage {
    /// Literal string repetition uses this number as its repeat count.
    repetition_count: bool,
    /// A simple copy/default/constant offset preserves a scalar count role.
    count_role_source: Option<usize>,
    buffer_size: bool,
    size_role_source: Option<usize>,
    /// Function/table alternatives can share a callable role; scalar
    /// alternatives cannot be named from a call made in only one branch.
    typeof_non_callable: bool,
    /// Distinct string field keys read as `local.Field` / `local["Field"]`.
    string_fields_read: FxHashSet<String>,
    /// Invoked directly: `local(...)`.
    used_as_callee: bool,
    /// Indexed by a non-string-literal key (`local[i]`), i.e. array/map access.
    dynamic_indexed: bool,
    /// Iterated over by a generic-for.
    iterated: bool,
    /// Some `local.Field = ...` write (a mutated record is `state`, not `props`).
    field_written: bool,
    /// `local[k] = ...` keyed write occurred inside a loop (an accumulator fill).
    keyed_assign_in_loop: bool,
    /// How many fills store a `createElement(...)` value (`local[k] = e(...)` or
    /// `table.insert(local, e(...))`) — a React children map needs >=2, or >=1 in
    /// a loop. Counting elements (not total assigns) avoids mislabeling a config
    /// table that merely holds one nested element as `children`.
    create_element_fill_count: u32,
    create_element_fill_in_loop: bool,
    /// `table.insert(local, ...)` inside a loop.
    table_insert_in_loop: bool,
    /// Homogeneous collection fills whose values are RBXScriptConnections.
    /// Unknown/mixed fills conflict so a table is never optimistically called
    /// `connections` after also storing unrelated values.
    connection_fills: u32,
    unknown_collection_fill: bool,
    /// Semantic sources written into an array/map container. Local sources are
    /// stored by address (never as `RcLocal`) so the census cannot perturb the
    /// Arc-count based unused-local test. They are resolved after the naming
    /// collector has seen the whole tree.
    collection_value_sources: FxHashSet<FillSource>,
    /// Semantic sources used as dynamic map keys (`map[key] = value`). These are
    /// optional: a unanimous value can still name a collection when its keys are
    /// opaque, while a unanimous key upgrades `models` to `modelsByPlayer`.
    collection_key_sources: FxHashSet<FillSource>,
    unknown_collection_key: bool,
    /// At least one fill had no trustworthy semantic source. A mixed/unknown
    /// collection is deliberately left at its existing name.
    unknown_semantic_fill: bool,
    /// Exact update-shape facts for otherwise mute numeric/boolean state.
    counter_updates: u32,
    counter_invalid_write: bool,
    boolean_writes: u32,
    boolean_invalid_write: bool,
    boolean_guarded: bool,
    /// Used as the saved side of `os.clock() - local` / `tick() - local`.
    elapsed_clock_base: bool,
    clock_writes: u32,
    clock_invalid_write: bool,
    /// A multi-result/vararg assignment may write this slot without an explicit
    /// one-to-one RHS node. Such a write invalidates every value-shape consensus.
    unknown_value_write: bool,
    /// RHS names must agree before traversal can publish one to other locals.
    assignment_name: Option<String>,
    assignment_name_conflict: bool,
    assignment_sources: u8,
    incoming_parameter: bool,
    object_name: Option<String>,
    object_name_conflict: bool,
    /// Returned from its enclosing block/function.
    returned: bool,
    /// Stored as the value of a callback-shaped table field (`onClose = local`).
    callback_field_name: Option<String>,
    callback_name_conflict: bool,
    /// Implied type from a `typeof(x)`/`type(x)` guard, collapsed to a small
    /// stable tag (see [`type_tag`]). `None` until a guard is seen.
    typeof_type: Option<&'static str>,
    /// Two *different* type guards were seen on this local — it is genuinely
    /// polymorphic, so the namer refuses to name it from a type.
    typeof_conflict: bool,
    /// Used as the receiver of an instance-shaped method call (see
    /// [`INSTANCE_METHODS`]).
    instance_method_seen: bool,
    /// String-literal field KEY this local was stored INTO (`obj.Key = local`):
    /// a setter/ctor writes a param's value into a named field, so the field
    /// names the param (`self.range = p2` -> `range`). A direct dataflow fact,
    /// not a guess. `None` until a store is seen.
    field_store_key: Option<String>,
    /// The same local was stored into two *different* fields — ambiguous, so the
    /// namer refuses rather than pick one (mirrors `typeof_conflict`).
    field_store_conflict: bool,
    /// Used as the receiver of a string method (`local:gsub(...)`) — the local is
    /// a string (see [`STRING_METHODS`]).
    string_method_seen: bool,
    /// A known name-string API slot this local fills as an ARGUMENT
    /// (`x:FindFirstChild(local)` -> `"childName"`; `x:GetAttribute(local)` ->
    /// `"attributeName"`). `None` until such a use is seen.
    api_slot: Option<&'static str>,
    /// The local fills two *different* API slots — ambiguous, refuse.
    api_slot_conflict: bool,
    /// Literal attribute key this local sets (`x:SetAttribute("Key", local)` ->
    /// `"Key"`): the key is a source identifier naming the value. `None` until
    /// seen.
    attr_key: Option<String>,
    /// The local set two *different* attribute keys — ambiguous, refuse.
    attr_key_conflict: bool,
    /// Type implied by a `local or DEFAULT` fallback whose LEFT operand is this
    /// local (`number`/`string`/`table`). Reinforces a missing `typeof` guard.
    or_default_type: Option<&'static str>,
    /// Two *different* default types were seen — refuse.
    or_default_conflict: bool,
    /// `local = local + <non-unit>` running-sum updates (a `total`), with the
    /// invalidating write flag mirroring the counter facts.
    accumulator_updates: u32,
    accumulator_invalid_write: bool,
    /// `local = math.max(local, E)` (or `min`) updates, a running extremum
    /// ([`extremum_update`]): which one, the noun of every `E` where they
    /// agree, and the invalidating write flag.
    /// Writes of the local that are an empty table, and stores into it of
    /// `true` (a set) or of anything else.
    empty_table_writes: u32,
    true_fills: u32,
    other_fill: bool,
    extremum: Option<&'static str>,
    extremum_noun: Option<String>,
    extremum_noun_conflict: bool,
    extremum_invalid_write: bool,
    /// Some write starts it at a zero vector ([`is_zero_vector`]).
    zero_vector_start: bool,
    /// Written `sum / #list`, by the local divided: a mean when that local
    /// is a running sum.
    mean_of: Option<usize>,
    /// `#local` was taken — the local is a sequence.
    length_taken: bool,
    /// `local[<number literal>]` / `local[<numeric-for counter>]` — indexed
    /// like an array.
    numeric_indexed: bool,
    /// Indexed by a Fusion special key (`local[Children]`,
    /// `local[OnEvent("Activated")]`): a component's `props` table.
    props_key_indexed: bool,
    /// Receiver of a method that is neither a string nor an Instance method
    /// (`local:PauseRender()`): a user object.
    custom_method_seen: bool,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
enum FillSource {
    Static(Hint),
    Local(usize),
}

fn note_callback_name(local: &RcLocal, name: String, usage: &mut FxHashMap<usize, LocalUsage>) {
    let entry = usage.entry(local_ptr(local)).or_default();
    match &entry.callback_field_name {
        None => entry.callback_field_name = Some(name),
        Some(existing) if existing != &name => entry.callback_name_conflict = true,
        _ => {}
    }
}

fn is_connection_value(value: &RValue) -> bool {
    match value {
        RValue::MethodCall(call) | RValue::Select(Select::MethodCall(call)) => {
            matches!(call.method.as_str(), "Connect" | "Once" | "ConnectParallel" | "connect")
        }
        RValue::Table(table) if !table.0.is_empty() => {
            table.0.iter().all(|(_, value)| is_connection_value(value))
        }
        _ => false,
    }
}

fn table_entry_hint(table: &Table) -> Option<String> {
    let mut stem = None;
    for (key, _) in &table.0 {
        let Some(key) = key.as_ref().and_then(string_literal) else {
            continue;
        };
        let Some(prefix) = key.strip_suffix("Key").filter(|prefix| !prefix.is_empty()) else {
            continue;
        };
        let Some(candidate) = sanitize(prefix) else {
            continue;
        };
        match &stem {
            None => stem = Some(candidate),
            Some(existing) if existing != &candidate => return None,
            _ => {}
        }
    }
    stem.and_then(|stem| sanitize_preserve(&format!("{stem}Entry")))
}

fn fill_source(value: &RValue) -> Option<FillSource> {
    let source = match value {
        RValue::Local(local) => match current_name(local) {
            Some(name) if !is_generic_semantic_name(&name) => FillSource::Static(Hint { name, score: 100, role: NameRole::Noun }),
            _ => FillSource::Local(local_ptr(local)),
        },
        RValue::Table(table) => FillSource::Static(Hint { name: table_entry_hint(table)?, score: 52, role: NameRole::Noun }),
        _ => {
            let name = rvalue_hint(value)?;
            let role = rvalue_name_role(value, &name, 0);
            FillSource::Static(Hint { name, score: 60, role })
        }
    };
    match &source {
        FillSource::Static(hint) if is_generic_semantic_name(&hint.name) => None,
        _ => Some(source),
    }
}

fn note_map_key(local: &RcLocal, key: &RValue, usage: &mut FxHashMap<usize, LocalUsage>) {
    let entry = usage.entry(local_ptr(local)).or_default();
    if let Some(source) = fill_source(key) {
        entry.collection_key_sources.insert(source);
    } else {
        entry.unknown_collection_key = true;
    }
}

fn note_collection_fill(local: &RcLocal, value: &RValue, usage: &mut FxHashMap<usize, LocalUsage>) {
    let entry = usage.entry(local_ptr(local)).or_default();
    if matches!(value, RValue::Literal(Literal::Boolean(true))) {
        entry.true_fills += 1;
    } else {
        entry.other_fill = true;
    }
    if is_connection_value(value) {
        entry.connection_fills += 1;
        entry
            .collection_value_sources
            .insert(FillSource::Static(Hint { name: "connection".to_string(), score: 60, role: NameRole::Noun }));
    } else {
        entry.unknown_collection_fill = true;
        if let Some(source) = fill_source(value) {
            entry.collection_value_sources.insert(source);
        } else {
            entry.unknown_semantic_fill = true;
        }
    }
}

fn is_number(value: &RValue, expected: f64) -> bool {
    matches!(value, RValue::Literal(Literal::Number(number)) if *number == expected)
}

fn is_counter_update(local: &RcLocal, value: &RValue) -> bool {
    let RValue::Binary(binary) = value else {
        return false;
    };
    if binary.operation != BinaryOperation::Add {
        return false;
    }
    (matches!(&*binary.left, RValue::Local(source) if local_ptr(source) == local_ptr(local))
        && is_number(&binary.right, 1.0))
        || (is_number(&binary.left, 1.0)
            && matches!(&*binary.right, RValue::Local(source)
                if local_ptr(source) == local_ptr(local)))
}

/// `local = local + X` (either side) where `X` is not the unit literal a
/// counter adds: a running sum. `X` may be any expression, including another
/// numeric literal (`elapsed = elapsed + 0.1`).
/// `math.max(local, E)` / `math.min(E, local)` (a local alias of either
/// too): `"max"` or `"min"`, and `E`.
fn extremum_update<'a>(local: &RcLocal, value: &'a RValue, aliases: &'a FxHashMap<usize, RValue>) -> Option<(&'static str, &'a RValue)> {
    let (RValue::Call(call) | RValue::Select(Select::Call(call))) = value else { return None };
    let callee = match call.value.as_ref() {
        RValue::Local(alias) => aliases.get(&local_ptr(alias))?,
        callee => callee,
    };
    let kind = match static_callee_of(callee)? {
        (Some("math"), "max") => "max",
        (Some("math"), "min") => "min",
        _ => return None,
    };
    let is_self = |side: &RValue| matches!(side, RValue::Local(source) if local_ptr(source) == local_ptr(local));
    match call.arguments.as_slice() {
        [own, other] | [other, own] if is_self(own) && !is_self(other) => Some((kind, other)),
        _ => None,
    }
}

/// A start a running extremum takes: a number, or `math.huge` either way.
fn extremum_start(value: &RValue) -> bool {
    match value {
        RValue::Literal(Literal::Number(_)) => true,
        RValue::Unary(unary) => unary.operation == UnaryOperation::Negate && extremum_start(&unary.value),
        RValue::Index(_) => static_callee_of(value) == Some((Some("math"), "huge")),
        _ => false,
    }
}

fn is_accumulator_update(local: &RcLocal, value: &RValue) -> bool {
    let RValue::Binary(binary) = value else {
        return false;
    };
    if binary.operation != BinaryOperation::Add {
        return false;
    }
    let is_self = |side: &RValue| {
        matches!(side, RValue::Local(source) if local_ptr(source) == local_ptr(local))
    };
    (is_self(&binary.left) && !is_number(&binary.right, 1.0))
        || (is_self(&binary.right) && !is_number(&binary.left, 1.0))
}

/// A zero vector (`Vector3.zero`, `vector.create(0, 0, 0)`, `Vector3.new()`,
/// through a local alias too, or the constant Luau folds it to): a sum
/// starts from it as from `0`.
fn is_zero_vector(value: &RValue, aliases: &FxHashMap<usize, RValue>) -> bool {
    const VECTORS: [(Option<&str>, &str); 3] = [(Some("Vector3"), "new"), (Some("Vector2"), "new"), (Some("vector"), "create")];
    match value {
        RValue::Literal(Literal::Vector(x, y, z)) => [x, y, z].iter().all(|component| **component == 0.0),
        RValue::Literal(Literal::VectorD(x, y, z)) => [x, y, z].iter().all(|component| **component == 0.0),
        RValue::Index(index) => matches!(static_callee_of(value), Some((Some("Vector3" | "Vector2" | "vector"), "zero")))
            && matches!(&*index.left, RValue::Global(_)),
        RValue::Call(call) | RValue::Select(Select::Call(call)) => {
            let callee = match &*call.value {
                RValue::Local(local) => aliases.get(&local_ptr(local)).unwrap_or(&call.value),
                callee => callee,
            };
            static_callee_of(callee).is_some_and(|name| VECTORS.contains(&name))
                && call.arguments.iter().all(|argument| is_number(argument, 0.0))
        }
        _ => false,
    }
}

fn keeps_assignment_role(local: &RcLocal, value: &RValue) -> bool {
    let is_self = |value: &RValue| matches!(value, RValue::Local(source) if source == local);
    match value {
        RValue::Local(_) => is_self(value),
        RValue::Unary(unary) => unary.operation == UnaryOperation::Negate && is_self(&unary.value),
        RValue::Binary(binary) => matches!(binary.operation,
            BinaryOperation::Add | BinaryOperation::Sub | BinaryOperation::Mul | BinaryOperation::Div
            | BinaryOperation::IDiv | BinaryOperation::Mod | BinaryOperation::Pow)
            && (is_self(&binary.left) || is_self(&binary.right)),
        // `x = lerp(x, goal, t)`, `s = s:lower()`: the value transformed in place.
        RValue::Call(call) | RValue::Select(Select::Call(call)) => call.arguments.iter().any(is_self),
        RValue::MethodCall(call) | RValue::Select(Select::MethodCall(call)) => {
            is_self(&call.value) || call.arguments.iter().any(is_self)
        }
        _ => false,
    }
}

fn note_local_write(local: &RcLocal, value: &RValue, aliases: &FxHashMap<usize, RValue>, usage: &mut FxHashMap<usize, LocalUsage>) {
    usage.entry(local_ptr(local)).or_default().count_role_source = count_role_source(value, 0);
    usage.entry(local_ptr(local)).or_default().size_role_source = size_role_source(value, 0);
    let entry = usage.entry(local_ptr(local)).or_default();
    if let RValue::Table(table) = value {
        for (key, value) in &table.0 {
            if let Some(key) = key { note_object_name(key, Some(value), entry); }
        }
        if table.0.is_empty() {
            entry.empty_table_writes += 1;
        }
    }
    // An in-place arithmetic update retains the noun; this is no type/effect proof.
    if !matches!(value, RValue::Literal(Literal::Nil)) && !keeps_assignment_role(local, value) {
        entry.assignment_sources = entry.assignment_sources.saturating_add(1);
        match assignment_hint(value, aliases) {
            Some(name) => match &entry.assignment_name {
                None => entry.assignment_name = Some(name),
                Some(previous) if previous != &name => entry.assignment_name_conflict = true,
                _ => {}
            },
            None => entry.assignment_name_conflict = true,
        }
    }
    if is_counter_update(local, value) {
        entry.counter_updates += 1;
    } else if !is_number(value, 0.0) {
        entry.counter_invalid_write = true;
    }
    if let RValue::Binary(binary) = value
        && binary.operation == BinaryOperation::Div
        && let (RValue::Local(sum), RValue::Unary(length)) = (&*binary.left, &*binary.right)
        && length.operation == UnaryOperation::Length
    {
        entry.mean_of = Some(local_ptr(sum));
    }
    match extremum_update(local, value, aliases) {
        // Against a constant it is a bound (`math.max(v, 0)`), not the largest seen.
        Some((kind, other)) if entry.extremum.is_none_or(|seen| seen == kind) && !matches!(other, RValue::Literal(_)) => {
            entry.extremum = Some(kind);
            match (rvalue_hint(other), &entry.extremum_noun) {
                (Some(noun), None) if !entry.extremum_noun_conflict => entry.extremum_noun = Some(noun),
                (Some(noun), Some(seen)) if &noun == seen => {}
                _ => {
                    entry.extremum_noun = None;
                    entry.extremum_noun_conflict = true;
                }
            }
        }
        None if extremum_start(value) => {}
        _ => entry.extremum_invalid_write = true,
    }
    if is_accumulator_update(local, value) {
        entry.accumulator_updates += 1;
    } else if is_zero_vector(value, aliases) {
        entry.zero_vector_start = true;
    } else if !matches!(value, RValue::Literal(Literal::Number(_)))
        && !is_counter_update(local, value)
    {
        entry.accumulator_invalid_write = true;
    }

    match value {
        RValue::Literal(Literal::Boolean(_)) => entry.boolean_writes += 1,
        // A nil declaration is an uninitialized boolean cell, not evidence of a
        // second semantic type. Every concrete write still has to be boolean.
        RValue::Literal(Literal::Nil) => {}
        _ => entry.boolean_invalid_write = true,
    }

    // `local lastUse = 0` before `lastUse = os.clock()`: a number start is "never yet".
    if is_time_read(value) {
        entry.clock_writes += 1;
    } else if !matches!(value, RValue::Literal(Literal::Nil | Literal::Number(_))) {
        entry.clock_invalid_write = true;
    }
}

fn note_unknown_local_write(local: &RcLocal, usage: &mut FxHashMap<usize, LocalUsage>) {
    let entry = usage.entry(local_ptr(local)).or_default();
    entry.counter_invalid_write = true;
    entry.accumulator_invalid_write = true;
    entry.boolean_invalid_write = true;
    entry.clock_invalid_write = true;
    entry.extremum_invalid_write = true;
    entry.unknown_value_write = true;
}

fn is_time_read(value: &RValue) -> bool {
    let (RValue::Call(call) | RValue::Select(Select::Call(call))) = value else {
        return false;
    };
    if !call.arguments.is_empty() {
        return false;
    }
    match &*call.value {
        RValue::Global(global) => global.0.as_slice() == b"tick",
        RValue::Index(index) => {
            global_name(&index.left) == Some("os")
                && matches!(index_key(index), Some("clock") | Some("time"))
        }
        _ => false,
    }
}

fn note_elapsed_clock_base(binary: &Binary, usage: &mut FxHashMap<usize, LocalUsage>) {
    if binary.operation == BinaryOperation::Sub
        && is_time_read(&binary.left)
        && let RValue::Local(local) = &*binary.right
    {
        usage
            .entry(local_ptr(local))
            .or_default()
            .elapsed_clock_base = true;
    }
}

fn note_call_usage(
    call: &Call,
    in_loop: bool,
    aliases: &FxHashSet<usize>,
    callee_aliases: &FxHashMap<usize, RValue>,
    usage: &mut FxHashMap<usize, LocalUsage>,
) {
    let callee = match &*call.value {
        RValue::Local(local) => callee_aliases.get(&local_ptr(local)).unwrap_or(&call.value),
        callee => callee,
    };
    if static_callee_of(callee) == Some((Some("string"), "rep"))
        && call.arguments.first().and_then(string_literal).is_some()
        && let Some(count) = call.arguments.get(1).and_then(|value| count_role_source(value, 0))
    {
        usage.entry(count).or_default().repetition_count = true;
    }
    if let Some((Some("buffer"), member)) = static_callee_of(callee)
        && crate::naming_api::buffer_arguments(member).first() == Some(&"size")
        && let Some(size) = call.arguments.first().and_then(|value| size_role_source(value, 0))
    {
        usage.entry(size).or_default().buffer_size = true;
    }
    if let RValue::Local(local) = &*call.value {
        usage.entry(local_ptr(local)).or_default().used_as_callee = true;
    }
    if let RValue::Index(index) = callee
        && index_key(index) == Some("insert")
        && let RValue::Global(global) = &*index.left
        && global.0.as_slice() == b"table"
        && let Some(RValue::Local(local)) = call.arguments.first()
    {
        if let Some(value) = call.arguments.get(1) {
            note_collection_fill(local, value, usage);
        }
        let pushes_element = call
            .arguments
            .get(1)
            .is_some_and(|value| is_create_element_call(value, aliases));
        let entry = usage.entry(local_ptr(local)).or_default();
        entry.table_insert_in_loop |= in_loop;
        // `table.insert(children, e(...))` in a loop is an array-style children map.
        if in_loop && pushes_element {
            entry.create_element_fill_count += 1;
            entry.create_element_fill_in_loop = true;
        }
    }

    // Stable standard-library argument slots (§2.C). These are positional API
    // contracts, not guesses from surrounding syntax, and disagreement is
    // handled by the same conflict-on-consensus gate as other slots.
    if let RValue::Index(callee) = callee
        && let RValue::Global(namespace) = &*callee.left
        && let Some(member) = string_literal(&callee.right)
    {
        let namespace = namespace.0.as_slice();
        let slots: &[&str] = match (namespace, member) {
            (b"math", "clamp") => &["value", "min", "max"],
            (b"task", "wait") => &["duration"],
            (b"task", "delay") => &["duration", "callback"],
            (b"task", "spawn" | "defer") | (b"coroutine", "wrap" | "create") => &["callback"],
            (b"string", "format") => &["formatString"],
            // The sequence-taking `table` operations: the first argument is an
            // array (`list`), never a record.
            (
                b"table",
                "insert" | "remove" | "sort" | "concat" | "unpack" | "find" | "clear" | "freeze"
                | "isfrozen" | "maxn",
            ) => &["list"],
            (b"Instance", "new") => &["className", "parent"],
            (b"CFrame", "new") if call.arguments.len() == 1 => &["position"],
            (b"TweenInfo", "new") => &["duration"],
            // Naming metadata only; syntactic globals do not prove runtime
            // API identity, purity, totality, or author-written annotations.
            (b"buffer", member) => crate::naming_api::buffer_arguments(member),
            _ => &[],
        };
        for (argument, slot) in call.arguments.iter().zip(slots) {
            if let RValue::Local(local) = argument {
                note_api_slot(local, slot, usage);
            }
        }
        // `string.sub(local, ...)` is the dot-call twin of `local:sub(...)`.
        if namespace == b"string"
            && STRING_METHODS.contains(&member)
            && let Some(RValue::Local(local)) = call.arguments.first()
        {
            usage.entry(local_ptr(local)).or_default().string_method_seen = true;
        }
    }
    // Fusion scope plumbing (`innerScope(outerScope, ...)`, `doCleanup(scope)`)
    // and state reads (`peek(state)`), whether called bare, through the
    // library table (`Fusion.peek(state)`) or through a local alias of it.
    if let Some(member) = callable_static_name(callee) {
        let slot = match member {
            // Fusion's docs name the scope an inner scope is made from
            // `outerScope`; the inner one is the `scope`.
            "innerScope" => Some("outerScope"),
            "deriveScope" | "doCleanup" => Some("scope"),
            "peek" => Some("state"),
            _ => None,
        };
        if let Some(slot) = slot
            && let Some(RValue::Local(local)) = call.arguments.first()
        {
            note_api_slot(local, slot, usage);
        }
    }
    // Global builtins with one stable positional contract.
    if let RValue::Global(global) = callee {
        let slots: &[&str] = match global.0.as_slice() {
            b"ipairs" | b"unpack" => &["list"],
            b"next" => {
                if let Some(RValue::Local(local)) = call.arguments.first() {
                    usage.entry(local_ptr(local)).or_default().iterated = true;
                }
                &[]
            }
            b"error" => &["message"],
            b"require" => &["moduleScript"],
            b"pcall" | b"xpcall" => &["callback"],
            _ => &[],
        };
        for (argument, slot) in call.arguments.iter().zip(slots) {
            if let RValue::Local(local) = argument {
                note_api_slot(local, slot, usage);
            }
        }
    }
}

/// Roblox/Lua `typeof`/`type` strings collapsed to a small stable tag. Only
/// `string`, `number`, `Instance` and `function` are nameable; every other
/// recognised type (and anything unrecognised) collapses to `"other"`, so two
/// *different* type guards on the same local register as a conflict without us
/// having to store arbitrary strings.
fn type_tag(type_name: &str) -> &'static str {
    match type_name {
        "string" => "string",
        "number" => "number",
        "table" => "table",
        "boolean" => "boolean",
        "nil" => "nil",
        "Instance" => "Instance",
        "function" => "function",
        _ => "other",
    }
}

/// The `RcLocal` of a bare `typeof(x)` / `type(x)` call, or `None`. Requires
/// exactly one argument that is a plain local, so `typeof(x.Field)`,
/// `typeof(f())` and `typeof(a) == typeof(b)` are all rejected.
fn typeof_call_local(rvalue: &RValue) -> Option<&RcLocal> {
    let call = match rvalue {
        RValue::Call(call) | RValue::Select(Select::Call(call)) => call,
        _ => return None,
    };
    let RValue::Global(global) = &*call.value else {
        return None;
    };
    if global.0.as_slice() != b"typeof" && global.0.as_slice() != b"type" {
        return None;
    }
    if call.arguments.len() != 1 {
        return None;
    }
    match &call.arguments[0] {
        RValue::Local(local) => Some(local),
        _ => None,
    }
}

/// `typeof(x) == "T"` / `typeof(x) ~= "T"` (either operand order) -> `(x, "T")`.
/// Both `==` and `~=` are read as "x is intended to be of type T": a `~=` guard
/// is the idiomatic early-return form (`if typeof(x) ~= "string" then return end`)
/// and still tells us the param's type.
fn type_guard_parts(binary: &Binary) -> Option<(&RcLocal, &str)> {
    if let Some(local) = typeof_call_local(&binary.left)
        && let Some(type_name) = string_literal(&binary.right)
    {
        return Some((local, type_name));
    }
    if let Some(local) = typeof_call_local(&binary.right)
        && let Some(type_name) = string_literal(&binary.left)
    {
        return Some((local, type_name));
    }
    None
}

/// Instance-shaped methods: a local used as the receiver of one of these is very
/// likely a Roblox `Instance`. `IsA` is deliberately excluded — it routes through
/// `set_isa_hint`, which yields the more specific class word at a higher score.
const INSTANCE_METHODS: &[&str] = &[
    "FindFirstChild",
    "FindFirstChildOfClass",
    "FindFirstChildWhichIsA",
    "FindFirstAncestor",
    "WaitForChild",
    "GetChildren",
    "GetDescendants",
    "GetPivot",
    "PivotTo",
    "Clone",
    "Destroy",
    "GetAttribute",
    "SetAttribute",
    "GetFullName",
    "IsDescendantOf",
    "ScaleTo",
    "GetBoundingBox",
    "IsA",
    "HasTag",
    "AddTag",
    "RemoveTag",
    "GetTags",
    "IsAncestorOf",
    "GetPropertyChangedSignal",
    "FindFirstAncestorOfClass",
    "FindFirstAncestorWhichIsA",
];

/// String methods: a local used as the receiver of one of these is a string.
/// Kept strictly disjoint from [`INSTANCE_METHODS`] so the two never both fire on
/// one local (a string is not an Instance). Only the unambiguous `string` library
/// methods are listed.
const STRING_METHODS: &[&str] = &[
    "sub", "gsub", "gmatch", "match", "find", "lower", "upper", "split", "rep", "byte", "len",
    "format",
];

/// Methods of the Roblox value types (Vector3/CFrame/Color3/UDim2/...): a
/// receiver of one is a value, not a user object, so they are excluded from
/// the `object` hypernym evidence.
const VALUE_TYPE_METHODS: &[&str] = &[
    "Lerp", "Dot", "Cross", "Unit", "FuzzyEq", "Angle", "Max", "Min", "Abs", "Ceil", "Floor",
    "Sign", "ToObjectSpace", "ToWorldSpace", "PointToObjectSpace", "PointToWorldSpace",
    "VectorToObjectSpace", "VectorToWorldSpace", "Inverse", "GetComponents", "ToEulerAnglesXYZ",
    "ToEulerAnglesYXZ", "ToAxisAngle", "ToOrientation", "Orthonormalize", "ToHSV", "ToHex",
];

/// Instance lookups whose first ARGUMENT is a child NAME string. Restricted to the
/// two that genuinely take a name (`FindFirstChildOfClass`/`WhichIsA` take a class
/// name, not a child name, so they are excluded — naming their arg `childName`
/// would mislead).
const CHILD_LOOKUP_METHODS: &[&str] = &["FindFirstChild", "WaitForChild"];

/// Record method-call facts: receiver-side (instance/string shape) and
/// argument-side (a bare-local argument is named after the API slot it fills).
fn note_method_usage(method_call: &MethodCall, usage: &mut FxHashMap<usize, LocalUsage>) {
    let method = method_call.method.as_str();
    if let RValue::Local(local) = &*method_call.value {
        if INSTANCE_METHODS.contains(&method) {
            usage
                .entry(local_ptr(local))
                .or_default()
                .instance_method_seen = true;
        }
        if STRING_METHODS.contains(&method) {
            usage
                .entry(local_ptr(local))
                .or_default()
                .string_method_seen = true;
        }
        if !INSTANCE_METHODS.contains(&method)
            && !STRING_METHODS.contains(&method)
            && !VALUE_TYPE_METHODS.contains(&method)
        {
            usage
                .entry(local_ptr(local))
                .or_default()
                .custom_method_seen = true;
        }
    }
    if matches!(method, "Connect" | "Once" | "ConnectParallel")
        && let Some(RValue::Local(callback)) = method_call.arguments.first()
        && let RValue::Index(event) = &*method_call.value
        && let Some(event) = index_key(event)
    {
        let name = format!("on{}", capitalize_first(event));
        if let Some(name) = sanitize_preserve(&name) {
            note_callback_name(callback, name, usage);
        }
    }
    note_method_arg_usage(method_call, usage);
}

/// Name a bare-local ARGUMENT from the API slot it fills. The argument is a
/// *different* local from the receiver, so this never collides with the
/// receiver's instance hint. Only bare `RValue::Local` args qualify (a `p.Field`
/// or `p:Method()` arg is an `Index`/`MethodCall` node and is skipped).
fn note_method_arg_usage(method_call: &MethodCall, usage: &mut FxHashMap<usize, LocalUsage>) {
    let method = method_call.method.as_str();
    let args = &method_call.arguments;
    if method == "rep" && string_literal(&method_call.value).is_some()
        && let Some(count) = args.first().and_then(|value| count_role_source(value, 0))
    {
        usage.entry(count).or_default().repetition_count = true;
    }
    if CHILD_LOOKUP_METHODS.contains(&method)
        && let Some(RValue::Local(arg)) = args.first()
    {
        note_api_slot(arg, "childName", usage);
    }
    if method == "GetAttribute"
        && args.len() == 1
        && let Some(RValue::Local(arg)) = args.first()
    {
        note_api_slot(arg, "attributeName", usage);
    }
    // Roblox instance methods whose FIRST argument has one documented role.
    let first_slot = match method {
        "FireClient" | "InvokeClient" => Some("player"),
        "GetPlayerFromCharacter" => Some("character"),
        "IsDescendantOf" => Some("ancestor"),
        "IsAncestorOf" => Some("descendant"),
        "LoadAnimation" => Some("animation"),
        "PivotTo" | "SetPrimaryPartCFrame" => Some("cframe"),
        "MoveTo" => Some("position"),
        "IsA" | "FindFirstChildOfClass" | "FindFirstChildWhichIsA" | "FindFirstAncestorOfClass"
        | "FindFirstAncestorWhichIsA" => Some("className"),
        "GetPropertyChangedSignal" => Some("propertyName"),
        "FindFirstAncestor" => Some("ancestorName"),
        "GetService" => Some("serviceName"),
        "JSONDecode" => Some("json"),
        // `Instance:HasTag(tag)` (one arg) vs `CollectionService:HasTag(instance,
        // tag)` (two args): the arity tells the receiver kind apart.
        "HasTag" | "AddTag" | "RemoveTag" if args.len() == 1 => Some("tag"),
        "GetTagged" => Some("tag"),
        _ => None,
    };
    if let Some(slot) = first_slot
        && let Some(RValue::Local(arg)) = args.first()
    {
        note_api_slot(arg, slot, usage);
    }
    // Roblox methods whose every argument has one documented role.
    let receiver_tweens = match method_call.value.as_ref() {
        RValue::Local(receiver) => current_name(receiver)
            .or_else(|| usage.get(&local_ptr(receiver)).and_then(|entry| entry.assignment_name.clone()))
            .is_some_and(|name| name.contains("Tween")),
        RValue::Global(global) => global.0.windows(5).any(|window| window == b"Tween"),
        _ => false,
    };
    let slots: &[&str] = match method {
        "Raycast" => &["origin", "direction", "raycastParams"],
        "Create" if args.len() == 3 && receiver_tweens => &["instance", "tweenInfo", "goal"],
        "BulkMoveTo" => &["parts", "cframes"],
        _ => &[],
    };
    for (argument, slot) in args.iter().zip(slots) {
        if let RValue::Local(arg) = argument {
            note_api_slot(arg, slot, usage);
        }
    }
    if matches!(method, "HasTag" | "AddTag" | "RemoveTag") && args.len() == 2 {
        if let Some(RValue::Local(arg)) = args.first() {
            note_api_slot(arg, "instance", usage);
        }
        if let Some(RValue::Local(arg)) = args.get(1) {
            note_api_slot(arg, "tag", usage);
        }
    }
    // `x:SetAttribute("Key", local)` — the literal key is a source identifier
    // naming the value being written.
    if method == "SetAttribute"
        && let Some(key) = args.first().and_then(string_literal)
        && let Some(RValue::Local(arg)) = args.get(1)
    {
        let entry = usage.entry(local_ptr(arg)).or_default();
        match &entry.attr_key {
            None => entry.attr_key = Some(key.to_string()),
            Some(existing) if existing != key => entry.attr_key_conflict = true,
            _ => {}
        }
    }
}

/// Record (with conflict-on-disagreement) that `arg` fills the given API slot.
fn note_api_slot(arg: &RcLocal, slot: &'static str, usage: &mut FxHashMap<usize, LocalUsage>) {
    let entry = usage.entry(local_ptr(arg)).or_default();
    match entry.api_slot {
        None => entry.api_slot = Some(slot),
        Some(existing) if existing != slot => entry.api_slot_conflict = true,
        _ => {}
    }
}

fn count_role_source(value: &RValue, depth: usize) -> Option<usize> {
    if depth >= 8 { return None; }
    match value {
        RValue::Local(local) => Some(local_ptr(local)),
        RValue::Binary(binary)
            if matches!(binary.operation, BinaryOperation::Add | BinaryOperation::Sub | BinaryOperation::Or)
                && matches!(&*binary.right, RValue::Literal(Literal::Number(n)) if n.is_finite()) =>
            count_role_source(&binary.left, depth + 1),
        _ => None,
    }
}

// Scaling a byte capacity by a positive constant keeps its size role. This is
// naming context only: it proves neither a numeric value nor arithmetic purity.
fn size_role_source(value: &RValue, depth: usize) -> Option<usize> {
    if depth >= 8 { return None; }
    match value {
        RValue::Local(local) => Some(local_ptr(local)),
        RValue::Binary(binary)
            if matches!(binary.operation, BinaryOperation::Add | BinaryOperation::Sub | BinaryOperation::Or
                | BinaryOperation::Mul | BinaryOperation::Div | BinaryOperation::IDiv)
                && matches!(&*binary.right, RValue::Literal(Literal::Number(n)) if n.is_finite() && *n > 0.0) =>
            size_role_source(&binary.left, depth + 1),
        _ => None,
    }
}

fn note_object_name(key: &RValue, value: Option<&RValue>, entry: &mut LocalUsage) {
    if string_literal(key) == Some("Name") {
        match value.and_then(string_literal).and_then(sanitize) {
            Some(name) => match &entry.object_name {
                None => entry.object_name = Some(name),
                Some(previous) if previous != &name => entry.object_name_conflict = true,
                _ => {}
            },
            None => entry.object_name_conflict = true,
        }
    } else if !matches!(key, RValue::Literal(_)) {
        entry.object_name_conflict = true;
    }
}

/// Record that a param's value was stored into a named field (`obj.Key = param`):
/// the destination key names the param. Only a bare `RValue::Local` RHS qualifies
/// — a wrapped RHS (`obj.CFrame = CFrame.new(p5)`, `obj.X = f(p)`) is a
/// `Call`/`Index` node, so `p5`/`p` is correctly skipped (it is not *the* value of
/// that field). A string-literal key only (dynamic `t[i] = p` is excluded). Two
/// distinct destination keys flag a conflict (refuse, mirroring `note_type_guard`).
fn note_field_store(lvalue: &LValue, rvalue: Option<&RValue>, usage: &mut FxHashMap<usize, LocalUsage>) {
    let LValue::Index(index) = lvalue else {
        return;
    };
    if let RValue::Local(object) = &*index.left {
        note_object_name(&index.right, rvalue, usage.entry(local_ptr(object)).or_default());
    }
    let Some(key) = string_literal(&index.right) else {
        return;
    };
    let Some(RValue::Local(local)) = rvalue else {
        return;
    };
    let entry = usage.entry(local_ptr(local)).or_default();
    match &entry.field_store_key {
        None => entry.field_store_key = Some(key.to_string()),
        Some(existing) if existing != key => entry.field_store_conflict = true,
        _ => {}
    }
}

/// Record the implied type of a `param or DEFAULT` fallback (LEFT operand is the
/// param). Only literal/empty-table defaults are classified — they are
/// unambiguous. Two different default types flag a conflict (refuse).
fn note_or_default(binary: &Binary, usage: &mut FxHashMap<usize, LocalUsage>) {
    if binary.operation != BinaryOperation::Or {
        return;
    }
    let RValue::Local(local) = &*binary.left else {
        return;
    };
    let tag = match &*binary.right {
        RValue::Literal(Literal::Number(_)) => "number",
        RValue::Literal(Literal::String(_)) => "string",
        RValue::Table(table) if table.0.is_empty() => "table",
        _ => return,
    };
    let entry = usage.entry(local_ptr(local)).or_default();
    match entry.or_default_type {
        None => entry.or_default_type = Some(tag),
        Some(existing) if existing != tag => entry.or_default_conflict = true,
        _ => {}
    }
}

/// Record a `typeof(x)`/`type(x)` guard's implied type for `x`, flagging a
/// conflict if a different type was already seen (so the namer refuses rather
/// than guess).
fn note_type_guard(binary: &Binary, usage: &mut FxHashMap<usize, LocalUsage>) {
    if !matches!(
        binary.operation,
        BinaryOperation::Equal | BinaryOperation::NotEqual
    ) {
        return;
    }
    let Some((local, type_name)) = type_guard_parts(binary) else {
        return;
    };
    let tag = type_tag(type_name);
    // Absence makes a role optional; it is not a competing value shape.
    if tag == "nil" { return; }
    let entry = usage.entry(local_ptr(local)).or_default();
    entry.typeof_non_callable |= !matches!(tag, "function" | "table");
    match entry.typeof_type {
        None => entry.typeof_type = Some(tag),
        Some(existing) if existing != tag => entry.typeof_conflict = true,
        _ => {}
    }
}

/// Whether an index key is a Fusion special key: a local/global named
/// `Children`/`children`, or a call to `OnEvent`/`OnChange`/`Out`/`Ref`/
/// `Attribute*` (any case), all of which only ever key a props table.
fn is_props_special_key(key: &RValue, aliases: &FxHashMap<usize, String>) -> bool {
    const KEY_LOCALS: &[&str] = &["Children"];
    const KEY_CALLS: &[&str] = &[
        "OnEvent", "OnChange", "Out", "Ref", "Attribute", "AttributeChange", "AttributeOut",
    ];
    // `local Children = Fusion.Children` binds the special key to a local whose
    // NAME is not assigned yet; its declaration field key is the identity.
    let local_key = |local: &RcLocal| aliases.get(&local_ptr(local)).cloned();
    match key {
        RValue::Local(local) => local_key(local).is_some_and(|name| KEY_LOCALS.contains(&name.as_str())),
        RValue::Index(index) => index_key(index).is_some_and(|name| KEY_LOCALS.contains(&name)),
        RValue::Call(call) | RValue::Select(Select::Call(call)) => match &*call.value {
            RValue::Local(local) => {
                local_key(local).is_some_and(|name| KEY_CALLS.contains(&name.as_str()))
            }
            RValue::Index(index) => index_key(index).is_some_and(|name| KEY_CALLS.contains(&name)),
            _ => false,
        },
        _ => false,
    }
}

/// `local x = Y.Key` declarations anywhere in the tree, keyed by the local:
/// the field key a module-level alias was bound to (`Children`, `OnEvent`).
fn gather_usage(
    block: &mut Block,
    in_loop: bool,
    aliases: &FxHashSet<usize>,
    field_aliases: &FxHashMap<usize, String>,
    callee_aliases: &FxHashMap<usize, RValue>,
    usage: &mut FxHashMap<usize, LocalUsage>,
) {
    let mut context = UsageContext {
        aliases,
        field_aliases,
        callee_aliases,
        counters: Vec::new(),
    };
    gather_usage_in(block, in_loop, &mut context, usage);
}

/// Read-only census context: the React `createElement` aliases, the
/// `local x = Y.Key` field aliases, and the stack of enclosing numeric-for
/// counters (for `t[i]` array-shape detection).
struct UsageContext<'a> {
    aliases: &'a FxHashSet<usize>,
    field_aliases: &'a FxHashMap<usize, String>,
    /// What the single-write `local floor = math.floor` aliases call.
    callee_aliases: &'a FxHashMap<usize, RValue>,
    counters: Vec<usize>,
}

fn gather_usage_in(
    block: &mut Block,
    in_loop: bool,
    context: &mut UsageContext<'_>,
    usage: &mut FxHashMap<usize, LocalUsage>,
) {
    let aliases = context.aliases;
    for statement in &mut block.0 {
        // Complete this statement's facts before processing the collected child
        // functions, exactly as before, but discover them in the same traversal.
        let mut functions = Vec::new();
        statement.post_traverse_values(&mut |value| -> Option<()> {
            #[cfg(test)]
            preparation_tests::FUSED_USAGE_VALUES.with(|count| count.set(count.get() + 1));
            match value {
                Either::Right(RValue::Closure(closure)) => functions.push(closure.function.clone()),
                Either::Right(RValue::Index(index)) => {
                    if let RValue::Local(local) = &*index.left {
                        let entry = usage.entry(local_ptr(local)).or_default();
                        match string_literal(&index.right) {
                            Some(key) => {
                                entry.string_fields_read.insert(key.to_string());
                            }
                            None => {
                                entry.dynamic_indexed = true;
                                let numeric_key = match &*index.right {
                                    RValue::Literal(Literal::Number(_)) => true,
                                    RValue::Local(key) => context.counters.contains(&local_ptr(key)),
                                    _ => false,
                                };
                                if numeric_key {
                                    entry.numeric_indexed = true;
                                }
                                if is_props_special_key(&index.right, context.field_aliases) {
                                    entry.props_key_indexed = true;
                                }
                            }
                        }
                    }
                }
                Either::Right(RValue::Unary(unary)) => {
                    if unary.operation == UnaryOperation::Length
                        && let RValue::Local(local) = &*unary.value
                    {
                        usage.entry(local_ptr(local)).or_default().length_taken = true;
                    }
                }
                Either::Left(crate::LValue::Index(index)) => {
                    if let RValue::Local(local) = &*index.left {
                        let entry = usage.entry(local_ptr(local)).or_default();
                        match string_literal(&index.right) {
                            Some(_) => entry.field_written = true,
                            None => {
                                entry.dynamic_indexed = true;
                                if matches!(&*index.right, RValue::Literal(Literal::Number(_)))
                                    || matches!(&*index.right, RValue::Local(key) if context.counters.contains(&local_ptr(key)))
                                {
                                    entry.numeric_indexed = true;
                                }
                            }
                        }
                    }
                }
                Either::Right(RValue::Call(call))
                | Either::Right(RValue::Select(Select::Call(call))) => {
                    note_call_usage(call, in_loop, aliases, context.callee_aliases, usage)
                }
                Either::Right(RValue::Table(table)) => {
                    for (key, val) in &table.0 {
                        if let (Some(key), RValue::Local(local)) = (key.as_ref(), val)
                            && let Some(key) = string_literal(key)
                            && is_callback_key(key)
                        {
                            note_callback_name(local, key.to_string(), usage);
                        }
                    }
                }
                Either::Right(RValue::MethodCall(method_call))
                | Either::Right(RValue::Select(Select::MethodCall(method_call))) => {
                    note_method_usage(method_call, usage);
                }
                Either::Right(RValue::Binary(binary)) => {
                    note_type_guard(binary, usage);
                    note_or_default(binary, usage);
                    note_elapsed_clock_base(binary, usage);
                }
                _ => {}
            }
            None
        });

        match &*statement {
            Statement::Call(call) => note_call_usage(call, in_loop, aliases, context.callee_aliases, usage),
            Statement::MethodCall(method_call) => note_method_usage(method_call, usage),
            Statement::Assign(assign) => {
                for (index, lvalue) in assign.left.iter().enumerate() {
                    let rvalue = assign.right.get(index);
                    note_field_store(lvalue, rvalue, usage);
                    let Some(rvalue) = rvalue else { continue; };
                    if let LValue::Local(local) = lvalue {
                        note_local_write(local, rvalue, context.callee_aliases, usage);
                    }
                    if let crate::LValue::Index(index) = lvalue
                        && let RValue::Local(local) = &*index.left
                    {
                        if string_literal(&index.right).is_none() {
                            note_collection_fill(local, rvalue, usage);
                            note_map_key(local, &index.right, usage);
                        } else {
                            usage.entry(local_ptr(local)).or_default().other_fill = true;
                        }
                        let create_element = is_create_element_call(rvalue, aliases);
                        let entry = usage.entry(local_ptr(local)).or_default();
                        if in_loop {
                            entry.keyed_assign_in_loop = true;
                        }
                        if create_element {
                            entry.create_element_fill_count += 1;
                            if in_loop {
                                entry.create_element_fill_in_loop = true;
                            }
                        }
                    }
                }
                if assign
                    .right
                    .last()
                    .is_some_and(|value| matches!(value, RValue::Select(_) | RValue::VarArg(_)))
                {
                    for lvalue in assign.left.iter().skip(assign.right.len()) {
                        if let LValue::Local(local) = lvalue {
                            note_unknown_local_write(local, usage);
                        }
                    }
                }
            }
            Statement::Return(ret) => {
                for value in &ret.values {
                    if let RValue::Local(local) = value {
                        usage.entry(local_ptr(local)).or_default().returned = true;
                    }
                }
            }
            Statement::GenericFor(generic_for) => {
                for rvalue in &generic_for.right {
                    if let RValue::Local(local) = unwrap_iter_arg(rvalue, context.callee_aliases) {
                        usage.entry(local_ptr(local)).or_default().iterated = true;
                    }
                }
            }
            Statement::If(node) => {
                if let RValue::Local(local) = &node.condition {
                    usage.entry(local_ptr(local)).or_default().boolean_guarded = true;
                }
            }
            Statement::While(node) => {
                if let RValue::Local(local) = &node.condition {
                    usage.entry(local_ptr(local)).or_default().boolean_guarded = true;
                }
            }
            Statement::Repeat(node) => {
                if let RValue::Local(local) = &node.condition {
                    usage.entry(local_ptr(local)).or_default().boolean_guarded = true;
                }
            }
            _ => {}
        }

        // Recurse: closures reset the loop context; loops set it.
        for function in functions {
            let mut function = function.lock();
            for parameter in &function.parameters {
                usage.entry(local_ptr(parameter)).or_default().incoming_parameter = true;
            }
            gather_usage_in(&mut function.body, false, context, usage);
        }
        match &*statement {
            Statement::If(r#if) => {
                gather_usage_in(&mut r#if.then_block.lock(), in_loop, context, usage);
                gather_usage_in(&mut r#if.else_block.lock(), in_loop, context, usage);
            }
            Statement::While(r#while) => {
                gather_usage_in(&mut r#while.block.lock(), true, context, usage)
            }
            Statement::Repeat(repeat) => {
                gather_usage_in(&mut repeat.block.lock(), true, context, usage)
            }
            Statement::NumericFor(numeric_for) => {
                context.counters.push(local_ptr(&numeric_for.counter));
                gather_usage_in(&mut numeric_for.block.lock(), true, context, usage);
                context.counters.pop();
            }
            Statement::GenericFor(generic_for) => {
                gather_usage_in(&mut generic_for.block.lock(), true, context, usage)
            }
            _ => {}
        }
    }
}

/// The local of a `local v` / `local v = nil` empty declaration (the shape a
/// `conditional_expressions` diamond temp is declared with). Mirrors that pass's
/// `candidate_decl` (conditional_expressions.rs:141).
fn empty_decl_local(statement: &Statement) -> Option<RcLocal> {
    let Statement::Assign(assign) = statement else {
        return None;
    };
    if !assign.prefix || assign.parallel || assign.left.len() != 1 {
        return None;
    }
    if !(assign.right.is_empty()
        || matches!(assign.right.as_slice(), [RValue::Literal(Literal::Nil)]))
    {
        return None;
    }
    assign.left[0].as_local().cloned()
}

/// Whether `block` is exactly `[local? assigned-to `local`]` — one non-prefix
/// single assignment to `local` (an `if`/`else` arm of a diamond). Mirrors
/// `single_local_assignment_value` (conditional_expressions.rs:165).
fn arm_assigns_only(block: &Block, local: &RcLocal) -> bool {
    let [Statement::Assign(assign)] = block.0.as_slice() else {
        return false;
    };
    !assign.prefix
        && !assign.parallel
        && assign.left.len() == 1
        && assign.right.len() == 1
        && assign.left[0].as_local() == Some(local)
}

/// Collect the locals that look like `conditional_expressions` ternary-collapse
/// candidates: a `local v` empty decl, an `if` immediately after whose then/else
/// arms each *solely* assign `v`, and a use of `v` in the *immediately* following
/// statement. Naming such a temp from an arm RHS would make `is_generated_temp(v)`
/// false and suppress the collapse (+lines), so it must keep its generated name.
/// The strict adjacency is what keeps a 3-write/1-read temp whose use is NOT
/// adjacent (so it never collapses) nameable — e.g.
/// `local cFrame; if .. end; local a; local b; use(cFrame*a*b)`.
///
/// This is a deliberately CONSERVATIVE SUPERSET of what the pass actually
/// collapses: it does not mirror the pass's `replaceable_direct_rvalue_read_count
/// == 1` / `classify_replaceable_use` / `contains_unsupported_value` /
/// `complexity_allowed` gates (conditional_expressions.rs:110-124). So a few
/// adjacent-but-non-collapsible shapes (an `if v then`/`v.f = x` use, a
/// Closure/VarArg or over-complex arm) are over-matched: naming is suppressed and
/// the local keeps its `vN` name even though it survives. That is a pure
/// readability trade (never a semantic change, never +lines) on the safe side —
/// suppressing a name can only ever ENABLE a collapse, never break one.
#[cfg(test)]
fn collect_collapse_candidates(block: &mut Block, out: &mut FxHashSet<usize>) {
    let len = block.0.len();
    for i in 0..len {
        if i + 2 < len
            && let Some(local) = empty_decl_local(&block.0[i])
            && let Statement::If(r#if) = &block.0[i + 1]
            && arm_assigns_only(&r#if.then_block.lock(), &local)
            && arm_assigns_only(&r#if.else_block.lock(), &local)
            && block.0[i + 2].values_read().iter().any(|r| **r == local)
        {
            out.insert(local_ptr(&local));
        }
    }
    // Recurse into every nested block (the diamond may sit inside a branch,
    // loop, or closure body).
    for statement in &mut block.0 {
        let mut functions = Vec::new();
        statement.post_traverse_values(&mut |value| -> Option<()> {
            if let Either::Right(RValue::Closure(closure)) = value {
                functions.push(closure.function.clone());
            }
            None
        });
        for function in functions {
            collect_collapse_candidates(&mut function.lock().body, out);
        }
        match statement {
            Statement::If(r#if) => {
                collect_collapse_candidates(&mut r#if.then_block.lock(), out);
                collect_collapse_candidates(&mut r#if.else_block.lock(), out);
            }
            Statement::While(r#while) => {
                collect_collapse_candidates(&mut r#while.block.lock(), out)
            }
            Statement::Repeat(repeat) => collect_collapse_candidates(&mut repeat.block.lock(), out),
            Statement::NumericFor(nf) => collect_collapse_candidates(&mut nf.block.lock(), out),
            Statement::GenericFor(gf) => collect_collapse_candidates(&mut gf.block.lock(), out),
            _ => {}
        }
    }
}

/// Parameter metadata stays unchanged until naming applies its results. Keep
/// identities instead of owners, including through call-site consensus.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ParameterIdentity { ptr: usize, stable_id: u64 }
impl ParameterIdentity {
    fn of(local: &RcLocal) -> Self { Self { ptr: local_ptr(local), stable_id: local.stable_id() } }
}
type FunctionDefinitions = FxHashMap<usize, Vec<ParameterIdentity>>;

// Distinct historical selectors are deliberately kept distinct. The usage and
// field-alias censuses enter every closure, store addresses included
// (`t[function() x = 1 end] = v` reads and writes `x`), while definition
// discovery excludes internal loop markers.
#[derive(Clone, Copy)]
struct PreparationDomains { usage: bool, definitions: bool }

/// One read-only occurrence walk for naming prerequisites. The explicit domains
/// preserve historical selector differences; no fact survives this naming call.
/// All retained identities are numeric, so unused-local ownership stays exact.
#[derive(Default)]
struct NamingPreparation {
    create_element_aliases: FxHashSet<usize>,
    collapse_candidates: FxHashSet<usize>,
    class_signal_locals: FxHashSet<usize>,
    field_aliases: FxHashMap<usize, String>,
    callee_aliases: FxHashMap<usize, RValue>,
    counts: FxHashMap<usize, Usage>,
    identities: Option<FxHashMap<usize, u64>>,
    definitions: FunctionDefinitions,
    invalid_definitions: FxHashSet<usize>,
}

impl NamingPreparation {
    #[cfg(test)]
    fn collect(block: &Block) -> Self { Self::for_naming(block, false) }

    fn for_naming(block: &Block, collect_evidence: bool) -> Self {
        let mut result = Self { identities: collect_evidence.then(FxHashMap::default), ..Self::default() };
        result.block(block, PreparationDomains { usage: true, definitions: true });
        result.definitions.retain(|binder, _| !result.invalid_definitions.contains(binder));
        result.invalid_definitions = FxHashSet::default();
        result
    }

    fn usage(&mut self, local: &RcLocal) -> &mut Usage {
        let ptr = local_ptr(local);
        if let Some(identities) = &mut self.identities { identities.entry(ptr).or_insert(local.stable_id()); }
        self.counts.entry(ptr).or_default()
    }

    fn call(&mut self, call: &Call) {
        if global_name(&call.value) == Some("setmetatable")
            && let Some(RValue::Local(meta)) = call.arguments.get(1) {
            self.class_signal_locals.insert(local_ptr(meta));
        }
    }

    fn method(&mut self, call: &MethodCall) {
        if let RValue::Local(receiver) = &*call.value { self.class_signal_locals.insert(local_ptr(receiver)); }
    }

    fn expression(&mut self, value: &RValue, domains: PreparationDomains) {
        #[cfg(test)]
        preparation_tests::FUSED_EXPRESSIONS.with(|count| count.set(count.get() + 1));
        match value {
            RValue::Closure(closure) => {
                if domains.usage {
                    for upvalue in &closure.upvalues {
                        let (crate::Upvalue::Copy(local) | crate::Upvalue::Ref(local)) = upvalue;
                        self.usage(local).captured = true;
                    }
                }
                // No deduplication: shared bodies contribute once per occurrence,
                // and an indexed-LHS occurrence can have different active domains.
                self.block(&closure.function.lock().body, domains);
            }
            RValue::Call(call) | RValue::Select(Select::Call(call)) => self.call(call),
            RValue::MethodCall(call) | RValue::Select(Select::MethodCall(call)) => self.method(call),
            _ => {}
        }
        value.visit_rvalues(&mut |child| { self.expression(child, domains); true });
    }

    fn definitions(&mut self, assign: &crate::Assign) {
        let multi_tail = assign.right.last().is_some_and(|value| matches!(value, RValue::Select(_) | RValue::VarArg(_)));
        for (index, left) in assign.left.iter().enumerate() {
            let LValue::Local(binder) = left else { continue; };
            let ptr = local_ptr(binder);
            match assign.right.get(index) {
                Some(RValue::Closure(closure)) => {
                    let parameters = closure.function.lock().parameters.iter().map(ParameterIdentity::of).collect();
                    if self.definitions.insert(ptr, parameters).is_some() { self.invalid_definitions.insert(ptr); }
                }
                Some(RValue::Literal(Literal::Nil)) if assign.prefix => {}
                None if assign.prefix && !multi_tail => {}
                _ => { self.invalid_definitions.insert(ptr); }
            }
        }
    }

    fn block(&mut self, block: &Block, domains: PreparationDomains) {
        #[cfg(test)]
        preparation_tests::FUSED_STATEMENTS.with(|count| count.set(count.get() + block.len()));
        for window in block.windows(3) {
            if let Some(local) = empty_decl_local(&window[0])
                && let Statement::If(branch) = &window[1]
                && arm_assigns_only(&branch.then_block.lock(), &local)
                && arm_assigns_only(&branch.else_block.lock(), &local)
                && window[2].any_local_read(&mut |read| read == &local) {
                self.collapse_candidates.insert(local_ptr(&local));
            }
        }
        for statement in block.iter() {
            if domains.usage {
                statement.visit_local_reads(&mut |local| { self.usage(local).reads += 1; true });
                statement.visit_local_writes(&mut |local| { self.usage(local).writes += 1; true });
            }
            if let Statement::Assign(assign) = statement {
                if domains.definitions { self.definitions(assign); }
                if assign.prefix {
                    for (left, right) in assign.left.iter().zip(&assign.right) {
                        if domains.usage && let LValue::Local(local) = left && let Some(callee) = alias_callee(right) {
                            self.callee_aliases.insert(local_ptr(local), callee);
                        }
                        if let LValue::Local(local) = left && let RValue::Index(index) = right {
                            if domains.usage && let Some(key) = index_key(index) {
                                self.field_aliases.insert(local_ptr(local), key.to_string());
                            }
                            if index_key(index) == Some("createElement") {
                                self.create_element_aliases.insert(local_ptr(local));
                            }
                        }
                    }
                }
            }
            match statement {
                Statement::Call(call) => self.call(call),
                Statement::MethodCall(call) => self.method(call),
                _ => {}
            }
            let marker = matches!(statement, Statement::NumForInit(_) | Statement::NumForNext(_)
                | Statement::GenericForInit(_) | Statement::GenericForNext(_));
            let rhs_domains = PreparationDomains { usage: domains.usage, definitions: domains.definitions && !marker };
            // This one marker's old alias/capture selector intentionally differs
            // from Traverse. Keep its counter/limit/step order, including aliases
            // overwritten by closure bodies in either operand.
            if let Statement::NumForNext(next) = statement {
                self.expression(&next.counter.1, rhs_domains);
                self.expression(&next.limit, rhs_domains);
                self.expression(&next.step, rhs_domains);
            } else {
                statement.visit_rvalues(&mut |right| { self.expression(right, rhs_domains); true });
            }
            let lhs_domains = PreparationDomains { usage: domains.usage,
                definitions: domains.definitions && matches!(statement, Statement::Assign(_)) };
            statement.visit_lvalues(&mut |left| {
                left.visit_rvalues(&mut |value| { self.expression(value, lhs_domains); true });
                true
            });
            match statement {
                Statement::If(node) => {
                    self.block(&node.then_block.lock(), domains);
                    self.block(&node.else_block.lock(), domains);
                }
                Statement::While(node) => self.block(&node.block.lock(), domains),
                Statement::Repeat(node) => self.block(&node.block.lock(), domains),
                Statement::NumericFor(node) => self.block(&node.block.lock(), domains),
                Statement::GenericFor(node) => self.block(&node.block.lock(), domains),
                _ => {}
            }
        }
    }
}

fn rewind_scope_suffixes(cursors: &mut FxHashMap<String, usize>, released: &str) {
    let bytes = released.as_bytes();
    let mut split = bytes.len();
    while split > 0 && bytes[split - 1].is_ascii_digit() {
        split -= 1;
        // `name_spelling::suffixed` never produces a leading zero, and
        // separates the counter of a base ending in a digit with `_`.
        if bytes[split] != b'0'
            && let Ok(suffix) = released[split..].parse::<usize>()
            && suffix >= 2
        {
            let base = match released[..split].strip_suffix('_') {
                Some(base) if base.ends_with(|c: char| c.is_ascii_digit()) => base,
                _ => &released[..split],
            };
            if let Some(cursor) = cursors.get_mut(base) {
                *cursor = (*cursor).min(suffix);
            }
        }
    }
}

struct Namer {
    rename: bool,
    dont_reuse_var: bool,
    /// The global vector constants print through (`vector` or `Vector3`).
    vector_global: &'static str,
    module_hint: Option<String>,
    /// Names that may not currently be assigned to a local: every global
    /// referenced in the program (added once in `collect`, kept reserved
    /// program-wide so a referenced global is never shadowed) plus the names of
    /// every local that is CURRENTLY in scope. Lexically scoped names are added
    /// when a scope is entered and released (via `release`) when it ends, so two
    /// locals in disjoint/sibling scopes may reuse the same base name while two
    /// simultaneously-visible locals never collide.
    reserved: FxHashSet<String>,
    /// Names already assigned in this file when `dont_reuse_var` is enabled.
    /// Regular locals consult this set. Loop header locals add to it, but do not
    /// consult it, so sibling `for i` / `for k, v` loops stay idiomatic while
    /// later regular locals still avoid those names.
    used_file_names: FxHashSet<String>,
    /// Next suffix to try for a base in `dont_reuse_var` mode, avoiding repeated
    /// scans through `v2`, `v3`, ... in large files.
    next_file_suffix: FxHashMap<String, usize>,
    /// Scope-reusable suffix cursors; releasing a spelling restores every
    /// matching base's cursor, including bases that themselves end in digits.
    next_scope_suffix: FxHashMap<String, usize>,
    /// Preferred base name for a local, keyed by `local_ptr`.
    hints: FxHashMap<usize, Hint>,
    evidence: Option<crate::naming_evidence::Collector>,
    evidence_rule: &'static str,
    /// Broader context names that are safer than a narrow type name when usage
    /// proves the same local may hold several unrelated Instance classes.
    context_hints: FxHashMap<usize, String>,
    /// Class families observed through `:IsA(...)`, used to avoid naming a
    /// mixed-class local after only the first branch that inspected it.
    isa_families: FxHashMap<usize, String>,
    isa_conflicts: FxHashSet<usize>,
    isa_derived_hints: FxHashMap<usize, String>,
    /// Exact `Instance.new("Class")` assignment consensus. This is gathered
    /// across all writes before any class hint is applied, so branch traversal
    /// order cannot choose a misleading first class.
    instance_assignment_hints: FxHashMap<usize, String>,
    instance_assignment_conflicts: FxHashSet<usize>,
    /// Root locals declared from a table literal. A root-level final return of
    /// one of these locals can safely use the script/module name.
    module_table_locals: FxHashSet<usize>,
    /// Locals that have already been named.
    named: FxHashSet<usize>,
    /// Locals bound to a closure. Such a local keeps its (function-derived) name
    /// even when unused, so a recovered local function whose calls were inlined
    /// away by the Luau -O2 compiler reads as itself rather than `_`.
    closure_locals: FxHashSet<usize>,
    /// Per-local usage facts gathered before naming (see `LocalUsage`).
    usage: FxHashMap<usize, LocalUsage>,
    /// Locals aliased to `*.createElement` (see `collect_create_element_aliases`).
    create_element_aliases: FxHashSet<usize>,
    /// What the single-write `local floor = math.floor` aliases call.
    callee_aliases: FxHashMap<usize, RValue>,
    /// Read/write/capture counts, preserving the exact selectors and occurrence
    /// semantics of `inline_temps::collect_usage`, so `is_collapse_candidate`
    /// agrees bit-for-bit with the gate the elimination passes apply. Keyed by `local_ptr` (the
    /// Arc *address*), NOT `RcLocal` — holding an `RcLocal` here would keep a
    /// strong Arc clone alive for every local, inflating `Arc::count` and
    /// breaking `name_one`'s unused-local detection (`Arc::count == 1` -> `_`).
    /// See the note on `local_ptr`.
    counts: FxHashMap<usize, Usage>,
    /// Declaration temps with a MOVABLE RHS in exactly the single-use shape the
    /// later temp-inline / copy-cleanup passes fold away. Naming one of these
    /// from whole-tree facts (a collection fill, a counter) would keep it alive
    /// (+1 line), so `usage_based_hints` skips them — the fact then lands on
    /// nothing, and the copy disappears as before.
    movable_temp_locals: FxHashSet<usize>,
    /// How many enclosing functions (innermost first) have a first parameter
    /// used like an object (`p.field`, `p:method()`): a method candidate whose
    /// `p0` the later `recover_methods` pass may rename to `self`. Declaring a
    /// `local self` inside such a body would defeat that recovery, so the
    /// constructor `self` name is only minted at depth 0.
    receiver_like_depth: usize,
    /// Whether `collect` is currently walking the chunk's root block.
    at_root: bool,
    /// Locals matching the EXACT structural shape `conditional_expressions`
    /// collapses (`local v; if c then v=A else v=B end; use(v)` — adjacent).
    /// See `collect_collapse_candidates`.
    collapse_candidates: FxHashSet<usize>,
    /// Chunk-root aliases of a handle's PascalCase member: the name the member
    /// derives and its source spelling (see `root_alias_spelling`).
    root_spellings: FxHashMap<usize, (String, String)>,
    /// Locals carrying an OOP "class" signal (`setmetatable(_, X)`
    /// or a colon-call `X:m()`). Combined with an empty-
    /// table declaration `local X = {}` to name the class table `class`.
    /// See `collect_class_signals`.
    class_signal_locals: FxHashSet<usize>,
}

struct ParamConsensus {
    calls: usize,
    names: Vec<Option<Hint>>,
    valid: Vec<bool>,
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum ReusePolicy {
    FileUnique,
    LoopReusable,
}

/// The spelling of a declared local nothing reads. Its value is still
/// evaluated, so a name with strong evidence says what was read, as source
/// does: `local _player = data.Player`, or for a chunk's header import
/// exactly the source spelling (`local OnEvent = Fusion.OnEvent`, unused).
#[derive(Clone, Copy, Eq, PartialEq)]
enum UnusedSpelling {
    /// `_`: parameters, loop variables, tuple slots, weak evidence.
    Underscore,
    /// `_` and the hint: `local _contentScale = merged.ContentScale or 1`.
    Hinted,
    /// The hint as is, for a chunk-root `require`, `GetService` or field alias.
    SourceSpelled,
}

impl Namer {
    /// Whether `local` is a `conditional_expressions` ternary-collapse candidate
    /// — the exact gate that pass applies (`reads == 1 && writes == 3 &&
    /// !captured`, conditional_expressions.rs:99). Such a temp (`local v; if c
    /// then v = A else v = B end; use(v)`) must keep its generated `vN` name so
    /// `is_generated_temp(v)` stays true and the collapse fires; naming it from
    /// an arm RHS would suppress the collapse and leave the expanded if-else
    /// (+lines). Counts are stable between here and that pass (only recover_methods
    /// and a movable-temp inline run in between, neither of which alters a
    /// 3-write temp's read/write counts).
    fn is_collapse_candidate(&self, ptr: usize) -> bool {
        // Both the count gate (what the pass tests) AND the exact adjacency
        // structure must hold. The structural set keeps a 3-write/1-read temp
        // whose use is NOT adjacent (so it never actually collapses) nameable.
        self.collapse_candidates.contains(&ptr)
            && self
                .counts
                .get(&ptr)
                .is_some_and(|u| u.reads == 1 && u.writes == 3 && !u.captured)
    }

    #[track_caller]
    fn set_hint_ptr(&mut self, ptr: usize, name: String, score: u8) {
        self.set_hint_ptr_with_role(ptr, name, score, NameRole::Noun);
    }

    #[track_caller]
    fn set_hint_ptr_with_role(&mut self, ptr: usize, name: String, score: u8, role: NameRole) {
        if let Some(evidence) = &mut self.evidence {
            evidence.record(ptr, &name, score, self.evidence_rule, std::panic::Location::caller());
        }
        let replace = match self.hints.get(&ptr) {
            Some(existing) => (crate::NameTier::from_priority(score), score)
                > (crate::NameTier::from_priority(existing.score), existing.score),
            None => true,
        };
        if replace {
            self.hints.insert(ptr, Hint { name, score, role });
        }
    }

    #[track_caller]
    fn set_hint(&mut self, local: &RcLocal, name: String, score: u8) {
        if let Some(evidence) = &mut self.evidence {
            evidence.register(local_ptr(local), local.stable_id());
        }
        self.set_hint_ptr(local_ptr(local), name, score);
    }

    #[track_caller]
    fn set_hint_str(&mut self, local: &RcLocal, name: &'static str, score: u8) {
        self.set_hint(local, name.to_string(), score);
    }

    #[track_caller]
    fn set_context_hint_str(&mut self, local: &RcLocal, name: &'static str, score: u8) {
        self.context_hints
            .insert(local_ptr(local), name.to_string());
        self.set_hint_str(local, name, score);
    }

    #[track_caller]
    fn set_isa_derived_hint(&mut self, local: &RcLocal, name: String, score: u8) {
        let ptr = local_ptr(local);
        self.set_hint_ptr(ptr, name.clone(), score);
        if self
            .hints
            .get(&ptr)
            .is_some_and(|hint| hint.score == score && hint.name == name)
        {
            self.isa_derived_hints.insert(ptr, name);
        }
    }

    fn note_instance_assignment(&mut self, local: &RcLocal, name: String) {
        let ptr = local_ptr(local);
        match self.instance_assignment_hints.get(&ptr) {
            None => {
                self.instance_assignment_hints.insert(ptr, name);
            }
            Some(existing) if existing != &name => {
                self.instance_assignment_conflicts.insert(ptr);
            }
            _ => {}
        }
    }

    fn set_isa_hint(&mut self, local: &RcLocal, class_name: &str) {
        let Some(hint) = class_name_hint(class_name) else {
            return;
        };

        let ptr = local_ptr(local);
        let family = class_hint_family(class_name);
        if self.isa_conflicts.contains(&ptr) {
            return;
        }
        if let Some(existing_family) = self.isa_families.get(&ptr) {
            if existing_family != &family {
                self.isa_conflicts.insert(ptr);
                if let Some(derived) = self.isa_derived_hints.remove(&ptr)
                    && self
                        .hints
                        .get(&ptr)
                        .is_some_and(|hint| hint.score <= 56 && hint.name == derived)
                {
                    self.hints.remove(&ptr);
                    if let Some(evidence) = &mut self.evidence {
                        evidence.invalidate(ptr, "conflicting_IsA_families");
                    }
                }
                if let Some(fallback) = self.context_hints.get(&ptr).cloned() {
                    self.set_hint(local, fallback, 56);
                } else {
                    // Checked against unrelated classes: still certainly an
                    // Instance, so say exactly that.
                    self.set_hint_str(local, "instance", 41);
                }
                return;
            }
            if self
                .isa_derived_hints
                .get(&ptr)
                .is_some_and(|existing| existing != &hint)
            {
                // Several concrete classes from one semantic family should use
                // the honest family name (`ParticleEmitter|Beam` -> `effect`),
                // never whichever `:IsA` happened to be visited first.
                self.set_isa_derived_hint(local, family.clone(), 56);
                return;
            }
        } else {
            self.isa_families.insert(ptr, family);
        }

        self.set_isa_derived_hint(local, hint, 55);
    }

    fn hint_name(&self, local: &RcLocal) -> Option<&str> {
        self.hints
            .get(&local_ptr(local))
            .map(|hint| hint.name.as_str())
    }

    fn local_known_name(&self, local: &RcLocal) -> Option<String> {
        current_name(local).or_else(|| self.hint_name(local).map(str::to_string))
    }

    fn resolve_fill_source(&self, source: &FillSource) -> Option<Hint> {
        let hint = match source {
            FillSource::Static(hint) => hint.clone(),
            FillSource::Local(ptr) => self.hints.get(ptr)?.clone(),
        };
        (!is_generic_semantic_name(&hint.name)).then_some(hint)
    }

    fn unanimous_fill_name(&self, sources: &FxHashSet<FillSource>) -> Option<Hint> {
        // A constructed object's name (`self`/`object`) says nothing about
        // the collection it is pushed into (`selfs` is not a word).
        let mut result: Option<Hint> = None;
        for source in sources {
            let hint = self.resolve_fill_source(source)?;
            if hint.role != NameRole::Noun || hint.score <= TYPE_HINT_SCORE { return None; }
            if matches!(hint.name.as_str(), "self" | "object") { return None; }
            match &mut result {
                None => result = Some(hint),
                Some(existing) if existing.name != hint.name => return None,
                Some(existing) => existing.score = existing.score.min(hint.score),
            }
        }
        result
    }

    /// Apply whole-tree state/container facts after `collect` has populated every
    /// RHS-derived hint. Deferring this step lets `map[k] = valueLocal` resolve
    /// `valueLocal` even when its declaration appears later in traversal order.
    fn usage_based_hints(&mut self) {
        let mut candidates = Vec::new();
        let ambiguous_instances: Vec<usize> = self
            .instance_assignment_hints
            .keys()
            .copied()
            .filter(|ptr| self.instance_assignment_conflicts.contains(ptr))
            .collect();
        for ptr in ambiguous_instances {
            // A lookup-derived class word (score 60) is no more trustworthy than
            // the conflicting constructor class. Remove it instead of letting
            // traversal order choose either concrete class.
            if self.hints.get(&ptr).is_some_and(|hint| hint.score <= 60) {
                self.hints.remove(&ptr);
                if let Some(evidence) = &mut self.evidence {
                    evidence.invalidate(ptr, "conflicting_Instance_constructors");
                }
            }
        }
        for (&ptr, name) in &self.instance_assignment_hints {
            if !self.instance_assignment_conflicts.contains(&ptr)
                && !self.collapse_candidates.contains(&ptr)
                && !self.movable_temp_locals.contains(&ptr)
                && !self
                    .usage
                    .get(&ptr)
                    .is_some_and(|usage| usage.unknown_value_write || usage.incoming_parameter)
            {
                candidates.push((ptr, name.clone(), 65, "instance_constructor_consensus"));
            }
        }
        for (&ptr, usage) in &self.usage {
            if !usage.object_name_conflict && !self.is_collapse_candidate(ptr)
                && !self.movable_temp_locals.contains(&ptr)
                && let Some(name) = &usage.object_name
            {
                candidates.push((ptr, name.clone(), 75, "literal_object_name"));
            }
            if self.collapse_candidates.contains(&ptr) || self.movable_temp_locals.contains(&ptr) {
                continue;
            }

            if !usage.unknown_semantic_fill
                && let Some(value) = self.unanimous_fill_name(&usage.collection_value_sources)
                && let Some(values) = pluralize(&value.name)
            {
                let key = (!usage.unknown_collection_key)
                    .then(|| self.unanimous_fill_name(&usage.collection_key_sources))
                    .flatten();
                let (name, score) = match key {
                    Some(key) if !name_ends_with_word(&values, &key.name) => {
                        (format!("{values}By{}", capitalize_first(&key.name)), 53.min(value.score).min(key.score))
                    }
                    _ => (values, 52.min(value.score)),
                };
                if let Some(name) = sanitize_preserve(&name) {
                    candidates.push((ptr, name, score, "collection_content_consensus"));
                }
            } else if !usage.unknown_semantic_fill
                && usage.collection_value_sources.iter().any(|source|
                    self.resolve_fill_source(source).is_some_and(|hint| hint.role == NameRole::Description))
            {
                // We know these are collected values, without inventing a noun
                // from a transform adjective. A returned loop result (35), API
                // slot or source role still outranks this neutral fallback.
                candidates.push((ptr, "values".to_string(), 30, "collection_transform_values"));
            }
            if usage.counter_updates > 0 && !usage.counter_invalid_write {
                candidates.push((ptr, "count".to_string(), 46, "counter_updates"));
            }
            // A numeric cell that only ever accumulates (`v = v + dt`) is a
            // running sum; a unit-step-only cell stays `count` (above).
            if usage.accumulator_updates > 0 && !usage.accumulator_invalid_write {
                // `Vector3.zero` names only a type; summing into it names the role.
                let score = if usage.zero_vector_start { 61 } else { 40 };
                candidates.push((ptr, "total".to_string(), score, "accumulator_updates"));
            }
            // `local seen = {}` stored only `seen[child] = true`: a set.
            if usage.true_fills > 0
                && !usage.other_fill
                && usage.empty_table_writes > 0
                && u32::from(usage.assignment_sources) == usage.empty_table_writes
                && !usage.incoming_parameter
            {
                let key = (!usage.unknown_collection_key)
                    .then(|| self.unanimous_fill_name(&usage.collection_key_sources))
                    .flatten();
                // A bare `set` yields to a role (`result`, returned).
                let (name, score) = match key {
                    Some(key) => (format!("{}Set", key.name), 44),
                    None => ("set".to_string(), 34),
                };
                if let Some(name) = sanitize_preserve(&name) {
                    candidates.push((ptr, name, score, "boolean_set"));
                }
            }
            // `best = math.max(best, lifetime(p))`: the largest seen.
            if let Some(kind) = usage.extremum
                && !usage.extremum_invalid_write
                && !usage.incoming_parameter
            {
                let name = match &usage.extremum_noun {
                    Some(noun) if noun.to_ascii_lowercase().starts_with(kind) => noun.clone(),
                    Some(noun) => format!("{kind}{}", capitalize_first(noun)),
                    None => format!("{kind}Value"),
                };
                if let Some(name) = sanitize_preserve(&name) {
                    candidates.push((ptr, name, 44, "running_extremum"));
                }
            }
            if usage.assignment_sources == 1
                && usage.mean_of.and_then(|sum| self.usage.get(&sum))
                    .is_some_and(|sum| sum.accumulator_updates > 0 && !sum.accumulator_invalid_write)
            {
                candidates.push((ptr, "average".to_string(), 45, "mean_of_running_sum"));
            }
            if usage.boolean_writes > 0 && usage.boolean_guarded && !usage.boolean_invalid_write {
                candidates.push((ptr, "flag".to_string(), 38, "boolean_guard"));
            }
            if usage.elapsed_clock_base && usage.clock_writes > 0 && !usage.clock_invalid_write {
                candidates.push((ptr, "lastTime".to_string(), 61, "clock_delta"));
            }
        }
        for (ptr, name, score, reason) in candidates {
            self.evidence_rule = reason;
            self.set_hint_ptr(ptr, name, score);
        }
    }

    fn callable_name(&self, rvalue: &RValue) -> Option<String> {
        callable_static_name(rvalue)
            .map(str::to_string)
            .or_else(|| {
                if let RValue::Local(local) = rvalue {
                    self.local_known_name(local)
                } else {
                    None
                }
            })
    }

    fn is_use_state_call(&self, call: &Call) -> bool {
        self.callable_name(&call.value)
            .is_some_and(|name| name == "useState")
    }

    /// `local success, result = pcall(f, ...)`, and the same for `xpcall`, whose
    /// handler argument comes before the callee's own arguments.
    fn apply_pcall_tuple_hints(&mut self, assign: &crate::Assign, call: &Call, left_start: usize) {
        let first_argument = match self.callable_name(&call.value).as_deref() {
            Some("pcall") => 1,
            Some("xpcall") => 2,
            _ => return,
        };
        if assign.left.len() < left_start + 2 {
            return;
        }

        if let Some(status) = assign.left[left_start].as_local() {
            self.set_hint_str(status, "success", 85);
        }

        let result_hint = call
            .arguments
            .first()
            .and_then(|callable| {
                if global_name(callable) == Some("require") {
                    call.arguments.get(first_argument).and_then(base_name_of)
                } else {
                    protected_call_result_hint(callable)
                }
            })
            .unwrap_or_else(|| "result".to_string());

        if let Some(result) = assign.left[left_start + 1].as_local() {
            self.set_hint(result, result_hint, 80);
        }
    }

    fn apply_use_state_tuple_hints(
        &mut self,
        assign: &crate::Assign,
        call: &Call,
        left_start: usize,
    ) {
        if !self.is_use_state_call(call) || assign.left.len() < left_start + 2 {
            return;
        }

        let Some(state) = assign.left[left_start].as_local() else {
            return;
        };
        let Some(setter) = assign.left[left_start + 1].as_local() else {
            return;
        };

        if let Some(setter_name) = self.local_known_name(setter)
            && let Some(state_name) = state_name_from_setter(&setter_name)
        {
            self.set_hint(state, state_name, 95);
            self.set_hint(setter, setter_name, 95);
            return;
        }

        if let Some(state_name) = self.local_known_name(state)
            && let Some(setter_name) = setter_name_for_state(&state_name)
        {
            self.set_hint(state, state_name, 95);
            self.set_hint(setter, setter_name, 95);
            return;
        }

        self.set_hint_str(state, "state", 70);
        self.set_hint_str(setter, "setState", 70);
    }

    fn collect_method_usage(&mut self, method_call: &MethodCall) {
        let RValue::Local(local) = &*method_call.value else {
            return;
        };

        match method_call.method.as_str() {
            "GetDescendants" => self.set_hint_str(local, "folder", 55),
            "IsA" => {
                if let Some(class_name) = method_call.arguments.first().and_then(string_literal) {
                    self.set_isa_hint(local, class_name);
                }
            }
            // The receiver of Fusion's scoped constructors (`scope:Computed(fn)`,
            // `scope:ForPairs(...)`, `scope:New("Frame")`) is universally named
            // `scope` in source. The distinctive members are required; a bare
            // `:Value(...)`/`:New(x)` is too generic on its own.
            "Computed" | "ForPairs" | "ForValues" | "ForKeys" | "Observer"
            | "deriveScope" | "Hydrate" | "Spring" | "Tween" => {
                self.set_hint_str(local, "scope", 50)
            }
            // `outerScope:innerScope(...)` makes the `scope` (Fusion's docs),
            // which outranks the receiver's own constructor calls.
            "innerScope" => self.set_hint_str(local, "outerScope", 51),
            "New" if method_call.arguments.first().and_then(string_literal).is_some() => {
                self.set_hint_str(local, "scope", 50)
            }
            // Cmdr's registry callback (`return function(registry)
            // registry:RegisterType(...) end`).
            "RegisterType" | "RegisterCommand" | "RegisterHook" | "RegisterTypePrefix"
            | "RegisterTypeAlias" | "RegisterCommandsIn" | "RegisterTypesIn" => {
                self.set_hint_str(local, "registry", 45)
            }
            // A Maid/Janitor: `maid:GiveTask(x)`, `maid:Add(function() ... end)`
            // (a closure task is what only a cleanup container accepts).
            "GiveTask" => self.set_hint_str(local, "maid", 41),
            "Add" if matches!(
                method_call.arguments.first(),
                Some(RValue::Closure(_))
                    | Some(RValue::Call(_))
                    | Some(RValue::MethodCall(_))
                    | Some(RValue::Select(_))
            ) =>
            {
                self.set_hint_str(local, "maid", 41)
            }
            // CFrame-only, Vector-only and connection-only methods name the
            // receiver by type.
            "ToObjectSpace" | "ToWorldSpace" | "PointToObjectSpace" | "PointToWorldSpace"
            | "VectorToObjectSpace" | "VectorToWorldSpace" | "Inverse" | "GetComponents"
            | "ToEulerAnglesXYZ" | "ToEulerAnglesYXZ" | "toEulerAnglesYXZ" | "ToAxisAngle"
            | "ToOrientation" | "Orthonormalize" => self.set_hint_str(local, "cframe", 45),
            "Dot" | "Cross" | "FuzzyEq" | "Angle" => self.set_hint_str(local, "vector", 41),
            "Disconnect" => self.set_hint_str(local, "connection", 45),
            // `:LoadAnimation` lives on Animator (and the deprecated Humanoid path).
            "LoadAnimation" => self.set_hint_str(local, "animator", 42),
            _ => {}
        }
    }

    /// A chunk-root alias of a handle's PascalCase member keeps the member's
    /// spelling, as source writes its header (`local Children =
    /// Fusion.Children`, `local Shared = ReplicatedStorage:WaitForChild(
    /// "Shared")`, `local KeyCode = Enum.KeyCode`). The base or receiver must
    /// be a handle: a global, a PascalCase-named local (a module or service),
    /// or a PascalCase path down from one. Values of ordinary locals and all
    /// locals inside functions stay camelCase (`local humanoid =
    /// character:WaitForChild("Humanoid")`).
    ///
    /// Returns the name the member alone derives (`children`) and its source
    /// spelling (`Children`): only a local whose winning name is the derived
    /// one is respelled, so stronger or conflicting evidence still decides.
    fn root_alias_spelling(&self, value: &RValue) -> Option<(String, String)> {
        let key = match value {
            // `script.Parent.Parent` navigates and `.Value` reads a property:
            // neither names a member.
            RValue::Index(index) => index_key(index)
                .filter(|&key| !matches!(key, "Parent" | "Value" | "Name" | "ClassName") && self.is_handle_path(&index.left, 0))?,
            RValue::MethodCall(call) | RValue::Select(Select::MethodCall(call))
                if matches!(call.method.as_str(), "WaitForChild" | "FindFirstChild" | "FindFirstAncestor")
                    && self.is_handle_path(&call.value, 0) =>
            {
                call.arguments.first().and_then(string_literal)?
            }
            _ => return None,
        };
        // A PascalCase word, not SCREAMING_CASE, and never a builtin global
        // (`local CFrame = Types.CFrame` would capture the library).
        let word = key.starts_with(|c: char| c.is_ascii_uppercase())
            && key.contains(|c: char| c.is_ascii_lowercase())
            && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
        if !word || crate::name_spelling::soft_reserved(key) {
            return None;
        }
        Some((sanitize(key)?, sanitize_preserve(key)?))
    }

    /// The spelling of `base`, the winning name of the local at `ptr`: the
    /// source spelling of a chunk-root alias (see `root_alias_spelling`),
    /// unless that is taken or the module's own name (`local crab =
    /// Mounts.Crab` in the module `Crab` reads better than `Crab2`).
    fn spelled(&self, ptr: usize, base: String) -> String {
        match self.root_spellings.get(&ptr) {
            Some((derived, spelling))
                if *derived == base
                    && !self.reserved.contains(spelling)
                    && self.module_hint.as_deref() != Some(spelling.as_str()) =>
            {
                spelling.clone()
            }
            _ => base,
        }
    }

    fn is_handle_path(&self, value: &RValue, depth: usize) -> bool {
        match value {
            // Roblox's handle globals, or a PascalCase one (`Enum`).
            RValue::Global(global) => matches!(global.0.as_slice(), b"game" | b"workspace" | b"script" | b"shared" | b"plugin" | b"_G")
                || global.0.first().is_some_and(u8::is_ascii_uppercase),
            RValue::Local(local) => {
                let ptr = local_ptr(local);
                current_name(local)
                    .or_else(|| self.hints.get(&ptr).map(|hint| self.spelled(ptr, hint.name.clone())))
                    .is_some_and(|name| name.starts_with(|c: char| c.is_ascii_uppercase()))
            }
            RValue::Index(index) if depth < 16 => {
                index_key(index).is_some_and(|key| key.starts_with(|c: char| c.is_ascii_uppercase()))
                    && self.is_handle_path(&index.left, depth + 1)
            }
            _ => false,
        }
    }

    /// Parent-qualified name for a *generic* guarded lookup
    /// (`folder and folder:FindFirstChild("Client")`, where `folder` is already
    /// named `plantedSeeds`, yields `plantedSeedsClient`). Returns the qualified
    /// name and its score, or `None` to fall back to the bare child name. Mirrors
    /// how the original source disambiguates colliding generic children
    /// (ground truth: `plantClientFolder`/`potClientFolder`). Score 63 sits just
    /// above the bare lookup (60) and the callback hint (62) and below every
    /// string-anchored hint (70+).
    fn guarded_lookup_qualified_hint(&self, rvalue: &RValue) -> Option<(String, u8)> {
        let RValue::Binary(binary) = rvalue else {
            return None;
        };
        // Same lookup extraction as Layer 1, so an `... or default` tail is peeled
        // here too (`placedPots and placedPots:FindFirstChild("Server") or nil`
        // still qualifies to `placedPotsServer`).
        let method_call = binary_lookup_method_call(binary)?;
        let child = method_call_hint(method_call)?;
        if !is_generic_lookup_child(&child) {
            return None;
        }
        // The receiver must be a plain local with a real (non-default) name that
        // doesn't already carry the child word, else qualifying adds nothing.
        let RValue::Local(receiver) = &*method_call.value else {
            return None;
        };
        let parent = self.local_known_name(receiver)?;
        if is_default_name(&parent) || name_ends_with_word(&parent, &child) {
            return None;
        }
        let qualified = sanitize(&format!("{}{}", parent, capitalize_first(&child)))?;
        Some((qualified, 63))
    }

    /// A local bound to a boolean-predicate call (`local v = isGraphicsDisabled(x)`)
    /// reads as the predicate's subject (`graphicsDisabled`), matching how source
    /// names such results (§2.7 Layer A). Only a direct call (not a method call)
    /// whose callee resolves to an `is`/`has` predicate name qualifies; non-predicate
    /// calls and a multi-return call's extra slots fall through untouched. The callee
    /// is usually a recovered `local function isX` reference, so resolution needs
    /// `callable_name` (its name lives on the closure hint set earlier in this
    /// top-down collect); a callee whose name isn't yet known is a safe no-op.
    fn predicate_call_hint(&self, rvalue: &RValue) -> Option<String> {
        let (RValue::Call(call) | RValue::Select(Select::Call(call))) = rvalue else {
            return None;
        };
        let name = self.callable_name(&call.value)?;
        sanitize(strip_predicate_prefix(crate::name_spelling::strip_private(&name))?)
    }

    /// A local bound to a factory/getter call reads as the call's subject:
    /// `local v = getOwnPlot()` -> `ownPlot`, `local v = createButton(...)` ->
    /// `button`, `local v = getOrCreateFXPart(...)` -> `fxPart`. The callee is
    /// resolved exactly as `predicate_call_hint` does (`callable_name` — a local
    /// function, a global, or an indexed method), then an allow-listed verb prefix
    /// is stripped (see `strip_verb_prefix`). The RHS is a `Call` (non-movable,
    /// `is_movable_single_value` = false), so the local is a guaranteed survivor of
    /// the inline/collapse passes — naming it can never suppress one (+lines-safe).
    fn verb_call_hint(&self, rvalue: &RValue) -> Option<String> {
        let (RValue::Call(call) | RValue::Select(Select::Call(call))) = rvalue else {
            return None;
        };
        let name = self.callable_name(&call.value)?;
        sanitize(strip_verb_prefix(crate::name_spelling::strip_private(&name))?)
    }

    /// Fusion's `use(state)` and `peek(state)` read a state object's current
    /// value, which reads as the field the state came from (`use(props.Size)`
    /// -> `size`), also behind a default (`use(stats.Level) or 1`).
    fn state_read_hint(&self, rvalue: &RValue) -> Option<String> {
        let value = match rvalue {
            RValue::Binary(binary) if binary.operation == BinaryOperation::Or => &*binary.left,
            value => value,
        };
        let (RValue::Call(call) | RValue::Select(Select::Call(call))) = value else {
            return None;
        };
        let [RValue::Index(index)] = call.arguments.as_slice() else {
            return None;
        };
        if !self.reads_state(call) {
            return None;
        }
        sanitize(index_key(index)?)
    }

    fn reads_state(&self, call: &Call) -> bool {
        self.callable_name(&call.value).is_some_and(|name| is_state_reader(&name))
    }

    /// The value read from a named state object: `use(textState)` -> `text`,
    /// `use(deviceScale)` -> `currentDeviceScale`. A generic state name
    /// (`value`, `computed`) says nothing about its value.
    fn state_value_hint(&self, rvalue: &RValue) -> Option<String> {
        let value = match rvalue {
            RValue::Binary(binary) if binary.operation == BinaryOperation::Or => &*binary.left,
            value => value,
        };
        let (RValue::Call(call) | RValue::Select(Select::Call(call))) = value else {
            return None;
        };
        let [RValue::Local(state)] = call.arguments.as_slice() else {
            return None;
        };
        if !self.reads_state(call) {
            return None;
        }
        state_value_name(&self.local_known_name(state)?)
    }

    /// A stored `TweenService:Create(...)` result reads as `tween` (the near-
    /// universal source name). Gated on the receiver actually being TweenService —
    /// `method == "Create"` alone is ambiguous (a custom class can define a
    /// `:Create()` constructor, e.g. `EmiliaFBXTalkFX:Create()`, which must NOT be
    /// named `tween`).
    fn tween_create_hint(&self, rvalue: &RValue) -> Option<String> {
        let (RValue::MethodCall(method_call) | RValue::Select(Select::MethodCall(method_call))) =
            rvalue
        else {
            return None;
        };
        if method_call.method != "Create" {
            return None;
        }
        self.is_tween_service(&method_call.value)
            .then(|| "tween".to_string())
    }

    /// Whether `receiver` denotes the TweenService — either a local resolving to
    /// the name `TweenService` (the GetService-preserved header local) or the
    /// inline `_:GetService("TweenService")` call.
    fn is_tween_service(&self, receiver: &RValue) -> bool {
        match receiver {
            RValue::Local(local) => self.local_known_name(local).as_deref() == Some("TweenService"),
            RValue::MethodCall(method_call) | RValue::Select(Select::MethodCall(method_call)) => {
                method_call.method == "GetService"
                    && method_call.arguments.first().and_then(string_literal)
                        == Some("TweenService")
            }
            _ => false,
        }
    }

    /// Singularize a generic-for element variable after the collection it
    /// iterates (`for index, crop in crops`). Higher priority (47) than the
    /// hardcoded `child`/`descendant` context names because it is derived from a
    /// real source identifier rather than guessed.
    /// Whether the loop iterates a collection named `list` alone ([`bare_collection`]).
    fn iterates_bare_collection(&self, right: &[RValue]) -> bool {
        right.first().is_some_and(|value| match unwrap_iter_arg(value, &self.callee_aliases) {
            RValue::Local(local) => self.local_known_name(local).as_deref().is_some_and(bare_collection),
            RValue::Index(index) => index_key(index).is_some_and(bare_collection),
            _ => false,
        })
    }

    fn collection_element_name(&self, right: &[RValue]) -> Option<String> {
        for rvalue in right {
            let name = match unwrap_iter_arg(rvalue, &self.callee_aliases) {
                RValue::Local(local) => self.local_known_name(local),
                RValue::Index(index) => index_key(index).map(str::to_string),
                _ => None,
            };
            if let Some(name) = name
                && let Some(singular) = element_name(&name)
            {
                return Some(singular);
            }
        }
        None
    }

    /// A local initialized to a table literal that is filled with React elements
    /// (`children`, score 48) or filled in a loop and returned (`result`, 35).
    fn children_or_result_hint(&mut self, local: &RcLocal) {
        let (children, result, connections) = match self.usage.get(&local_ptr(local)) {
            Some(usage) => (
                usage.create_element_fill_count >= 2 || usage.create_element_fill_in_loop,
                (usage.keyed_assign_in_loop || usage.table_insert_in_loop) && usage.returned,
                usage.connection_fills > 0 && !usage.unknown_collection_fill,
            ),
            None => (false, false, false),
        };
        if children {
            self.set_hint_str(local, "children", 48);
        } else if connections {
            self.set_hint_str(local, "connections", 52);
        } else if result {
            self.set_hint_str(local, "result", 35);
        }
    }

    /// A local assigned from `useRef`/`createRef` reads as `ref`. Source type
    /// annotations that would yield `frameRef`/`mountedRef` are gone in bytecode,
    /// so we emit the honest generic name rather than guess a stem.
    fn ref_hint(&mut self, local: &RcLocal, rvalue: &RValue) {
        if is_use_ref_call(rvalue) {
            self.set_hint_str(local, "ref", 50);
        }
    }

    /// A local stored under a callback-shaped table field (`onClose = local`)
    /// takes that key as its name (score 62). The key is a literal source string,
    /// so this is safe; it still yields to `useState` (95) and friends.
    fn callback_hint(&mut self, local: &RcLocal) {
        let key = self.usage.get(&local_ptr(local)).and_then(|usage| {
            (!usage.callback_name_conflict)
                .then(|| usage.callback_field_name.clone())
                .flatten()
        });
        if let Some(key) = key
            && let Some(name) = sanitize_preserve(&key)
        {
            self.set_hint(local, name, 62);
        }
    }

    /// Whether `local` is exactly the single-use temp shape the later
    /// `inline_single_use_temps` pass folds away (`reads == 1 && writes == 1 &&
    /// !captured`). Naming such a temp makes `is_generated_temp` false and
    /// suppresses that inline (+1 line), so movable-RHS rules must skip it.
    fn is_inlinable_temp(&self, local: &RcLocal) -> bool {
        self.counts
            .get(&local_ptr(local))
            .is_some_and(|u| u.reads == 1 && u.writes == 1 && !u.captured)
    }

    /// Declaration-only naming rules that need whole-tree facts or serve as a
    /// last resort. All are `+lines`-safe: every movable RHS shape is gated on
    /// the local NOT being an inlinable temp; a call/index/binary RHS is never
    /// inlined by the AST temp pass, so naming it is unconditional.
    fn declaration_fallback_hints(&mut self, local: &RcLocal, rvalue: &RValue) {
        let inlinable_temp = self.is_inlinable_temp(local);
        match rvalue {
            // `local v = setmetatable({}, Class)`: the constructed object. A
            // returned one is the idiomatic `self` of a constructor; otherwise
            // the honest `object`.
            RValue::Call(call) | RValue::Select(Select::Call(call))
                if global_name(&call.value) == Some("setmetatable") =>
            {
                let returned = self
                    .usage
                    .get(&local_ptr(local))
                    .is_some_and(|usage| usage.returned);
                // A captured `self` would be an upvalue named `self` inside the
                // nested closures, which blocks their own `p0 -> self` method
                // recovery; a chunk-level object is a module, not a `self`.
                let captured = self
                    .counts
                    .get(&local_ptr(local))
                    .is_some_and(|u| u.captured);
                let name = if returned && !captured && self.receiver_like_depth == 0 && !self.at_root
                {
                    "self"
                } else {
                    "object"
                };
                self.set_hint_str(local, name, 58);
            }
            // `local v = #x`: a length. Movable (Unary), so temp-gated.
            RValue::Unary(unary) if unary.operation == UnaryOperation::Length => {
                if !inlinable_temp {
                    self.set_hint_str(local, "count", 30);
                }
            }
            // `local v = items[i]`: one element of a named collection. An Index
            // RHS is never folded by the temp pass, so this is unconditional.
            RValue::Index(index) if string_literal(&index.right).is_none() => {
                let collection = match &*index.left {
                    RValue::Local(collection) => self.local_known_name(collection),
                    RValue::Index(inner) => index_key(inner).map(str::to_string),
                    RValue::Global(global) => std::str::from_utf8(&global.0).ok().map(str::to_string),
                    _ => None,
                };
                if let Some(collection) = &collection
                    && !is_default_name(collection)
                    && let Some(element) = element_name(collection)
                {
                    self.set_hint(local, element, 45);
                } else if collection.as_deref().is_some_and(bare_collection) {
                    self.set_hint_str(local, "item", 30);
                } else if let RValue::Local(collection) = &*index.left
                    && self.usage.get(&local_ptr(collection)).is_some_and(|usage| usage.typeof_conflict && usage.iterated)
                {
                    self.set_hint_str(local, "item", 39);
                }
            }
            _ => {}
        }
        // Lowest tier: the callee's own noun. Static callees only — a local
        // callee is usually a generically named parameter (`callback(...)`).
        let callee_noun = match rvalue {
            RValue::MethodCall(method_call) | RValue::Select(Select::MethodCall(method_call)) => {
                callee_noun_hint(&method_call.method)
            }
            RValue::Call(call) | RValue::Select(Select::Call(call)) => {
                match static_callee(call) {
                    // Library operations (`math.max`) are not nouns.
                    Some((Some("math" | "string" | "table" | "os" | "bit32" | "utf8" | "coroutine" | "task" | "debug" | "buffer" | "vector"), _))
                    | Some((None, _)) => None,
                    Some((Some(_), member)) => callee_noun_hint(member),
                    None => None,
                }
            }
            _ => None,
        };
        if let Some(name) = callee_noun {
            let member = match rvalue {
                RValue::MethodCall(call) | RValue::Select(Select::MethodCall(call)) => Some(call.method.as_str()),
                RValue::Call(call) | RValue::Select(Select::Call(call)) => static_callee(call).map(|(_, member)| member),
                _ => None,
            };
            // An explicit getter/factory subject carries more evidence than a
            // bare callee noun, while IsA/literal-child evidence still wins.
            let score = if member.is_some_and(|member| !CHILD_LOOKUP_METHODS.contains(&member)
                && strip_verb_prefix(&lower_first(member)).is_some()) {
                54
            } else { METHOD_NOUN_SCORE };
            let role = rvalue_name_role(rvalue, &name, 0);
            if let Some(evidence) = &mut self.evidence {
                evidence.register(local_ptr(local), local.stable_id());
            }
            self.set_hint_ptr_with_role(local_ptr(local), name, score, role);
        }
        // Bytecode type hint: the weakest evidence of all, and skipped on an
        // inlinable movable temp so it can never cost a line.
        let type_hint = local.0 .0.lock().type_hint().map(str::to_string);
        if let Some(hint) = type_hint
            && !(inlinable_temp && is_movable_single_value(rvalue))
        {
            self.set_hint(local, hint, TYPE_HINT_SCORE);
        }
    }

    fn callsite_argument_name(&self, value: &RValue) -> Option<Hint> {
        let hint = match value {
            RValue::Local(local) => match current_name(local) {
                Some(name) if !is_default_name(&name) => Some(Hint { name, score: 100, role: NameRole::Noun }),
                _ => self.hints.get(&local_ptr(local)).cloned(),
            },
            _ => rvalue_hint(value).map(|name| {
                let role = rvalue_name_role(value, &name, 0);
                // `Vector2.new(x, y)` names only its type: that is no stronger
                // than the parameter's own type annotation (`point: Vector2`).
                let score = if is_constructor_type_name(value, &name) { TYPE_HINT_SCORE } else { 60 };
                Hint { name, score, role }
            }),
        }?;
        (!is_default_name(&hint.name) && hint.name != "_").then_some(hint)
    }

    /// Name local-function parameters from unanimous semantic call-site sources
    /// (`render(petData)` / `render(record.PetData)` -> `petData`). Definitions
    /// come from the immutable preparation; call sites are read after hints are
    /// complete. Any unknown or disagreeing site invalidates that slot.
    fn interprocedural_param_hints(&mut self, block: &Block, definitions: &FunctionDefinitions) {
        if definitions.is_empty() {
            return;
        }

        let mut consensus = FxHashMap::<usize, ParamConsensus>::default();
        collect_local_function_calls(block, definitions, self, &mut consensus);
        let mut hints = Vec::new();
        for (binder, state) in consensus {
            if state.calls == 0 {
                continue;
            }
            let Some(parameters) = definitions.get(&binder) else {
                continue;
            };
            for (index, parameter) in parameters.iter().enumerate() {
                if state.valid.get(index) == Some(&true)
                    && let Some(name) = state.names.get(index).and_then(Clone::clone)
                {
                    hints.push((*parameter, name));
                }
            }
        }
        for (parameter, hint) in hints {
            self.apply_callsite_hint(parameter, hint);
        }
    }

    /// Name a parameter passed to a rebuilt helper call after the parameter it
    /// fills: `_texProp(p2)` of `local function _texProp(instance)` names `p2`
    /// `instance`. The inlined copy's uses of `p2` named it, and rebuilding
    /// the call moved them into the helper, whose parameter kept that name.
    /// Weaker than any evidence about `p2` itself: it names only a local that
    /// is never assigned (a parameter or loop variable, with no value of its
    /// own to be named after) and has no hint, when every such use agrees.
    fn argument_hints_from_parameters(&mut self, block: &Block, definitions: &FunctionDefinitions) {
        if definitions.is_empty() {
            return;
        }
        // Numeric identities only: no `RcLocal` clone may outlive this pass.
        let mut arguments = FxHashMap::<usize, Option<(u64, Hint)>>::default();
        visit_local_function_calls(block, definitions, &mut |call, _, parameters, _| {
            if call.rebuilt.is_none() {
                return;
            }
            for (argument, parameter) in call.arguments.iter().zip(parameters) {
                let RValue::Local(local) = argument else { continue };
                let ptr = local_ptr(local);
                let Some(hint) = self.hints.get(&parameter.ptr).filter(|hint| hint.score > TYPE_HINT_SCORE) else {
                    continue;
                };
                if self.hints.contains_key(&ptr)
                    || self.counts.get(&ptr).is_some_and(|usage| usage.writes > 0)
                    || current_name(local).is_some_and(|name| !is_default_name(&name))
                {
                    continue;
                }
                match arguments.entry(ptr).or_insert_with(|| Some((local.stable_id(), hint.clone()))) {
                    Some((_, agreed)) if agreed.name == hint.name && agreed.role == hint.role => {}
                    slot => *slot = None,
                }
            }
        });
        let mut arguments: Vec<_> = arguments.into_iter().filter_map(|(ptr, hint)| Some((ptr, hint?))).collect();
        arguments.sort_unstable_by_key(|&(_, (stable_id, _))| stable_id);
        for (ptr, (stable_id, hint)) in arguments {
            if let Some(evidence) = &mut self.evidence {
                evidence.register(ptr, stable_id);
            }
            self.set_hint_ptr_with_role(ptr, hint.name, ARGUMENT_HINT_SCORE.min(hint.score), hint.role);
        }
    }

    fn apply_callsite_hint(&mut self, parameter: ParameterIdentity, hint: Hint) {
        if let Some(evidence) = &mut self.evidence {
            evidence.register(parameter.ptr, parameter.stable_id);
        }
        self.set_hint_ptr_with_role(parameter.ptr, hint.name, 49.min(hint.score), hint.role);
    }

    /// A component parameter read as a record of named fields reads as `props`
    /// (score 50). Gated hard: the enclosing function must render an element, and
    /// the param must look like a read-only record (>=3 distinct string fields,
    /// never invoked, indexed, iterated, mutated, or `self`-like).
    /// A component's parameter read as a plain record: `props`, when the
    /// function also renders an element.
    fn props_param_qualifies(&self, param: &RcLocal) -> bool {
        match self.usage.get(&local_ptr(param)) {
            Some(usage) => {
                let distinct = usage.string_fields_read.len();
                let underscore = usage
                    .string_fields_read
                    .iter()
                    .filter(|field| field.starts_with('_'))
                    .count();
                distinct >= 3
                    && underscore * 2 <= distinct
                    && !usage.used_as_callee
                    && !usage.dynamic_indexed
                    && !usage.iterated
                    && !usage.field_written
            }
            None => false,
        }
    }

    /// Low-confidence presentational names inferred from how a *parameter* is used
    /// (§2.1). Every score sits below `props`/`callback`/`isa`, so these only fill
    /// a slot that would otherwise default to `p`, and a neutral hypernym is
    /// preferred over a guess — the goal is "better than `p`, never misleading".
    /// Signals are applied in strict precedence; the first match returns and the
    /// rest are skipped, so no two ever race on the same param.
    fn usage_param_hint(&mut self, param: &RcLocal) {
        let Some(usage) = self.usage.get(&local_ptr(param)) else {
            return;
        };
        // `.UserId` alone is common on plain data records and must not turn a
        // pet/user entry into `player`. `.Character` is Player-specific; the
        // UserId+DisplayName pair is also strong enough when Character is absent.
        let is_player = usage.string_fields_read.contains("Character")
            || (usage.string_fields_read.contains("UserId")
                && usage.string_fields_read.contains("DisplayName"));
        let instance_shaped = usage.instance_method_seen;
        let typeof_conflict = usage.typeof_conflict;
        let typeof_type = usage.typeof_type;

        // Different type branches describe a polymorphic input. A property or
        // loop in just one branch must not name the whole parameter's type.
        if typeof_conflict {
            self.set_hint_str(param, "value", 32);
            return;
        }
        if is_player {
            self.set_hint_str(param, "player", 44);
            return;
        }
        if instance_shaped {
            // typeof says scalar but it is used like an Instance -> contradiction.
            if matches!(typeof_type, Some("string") | Some("number")) {
                return;
            }
            self.set_hint_str(param, "instance", 42);
            return;
        }
        match typeof_type {
            Some("Instance") => self.set_hint_str(param, "instance", 41),
            Some("string") | Some("number") => self.set_hint_str(param, "value", 40),
            Some("function") => self.set_hint_str(param, "callback", 39),
            _ => {}
        }
    }

    /// Names a param from DATAFLOW facts about how its value is used (§param
    /// naming v1). Unlike `usage_param_hint` (a single early-return ladder of
    /// type GUESSES), these are independent and arbitrated purely by score via
    /// `set_hint`'s strict `>`, so a stronger signal always wins regardless of
    /// call order. All are intra-function and `+lines`-safe (a param is never an
    /// inliner candidate). Scores: a written source token (field key 48, attr key
    /// 47) outranks the type-hypernym band (api name-string 43, or-default options
    /// 41 / value 40, string-method value 40); the weakest GUESS (callee 37) sits
    /// below every existing param hint so it only fills an otherwise-`p` slot.
    fn param_dataflow_hint(&mut self, param: &RcLocal, declared: bool) {
        let Some(usage) = self.usage.get(&local_ptr(param)) else {
            return;
        };
        let instance_shaped = usage.instance_method_seen;
        let typeof_type = usage.typeof_type;
        let is_instance_typeof = typeof_type == Some("Instance");

        // A destination field key names the value written into it (dataflow fact).
        let field_name = if usage.field_store_conflict {
            None
        } else {
            usage
                .field_store_key
                .as_deref()
                .and_then(param_name_from_field_key)
        };
        // A literal attribute key is a source identifier naming the value — same
        // shape as a field key, so it strips `_`/trailing digits and refuses
        // generic keys identically (shared helper).
        let attr_name = if usage.attr_key_conflict {
            None
        } else {
            usage
                .attr_key
                .as_deref()
                .and_then(param_name_from_field_key)
        };
        if usage.typeof_conflict {
            // Explicit destination roles can still name a polymorphic value;
            // shape guesses below cannot. Preserve source/debug names as usual.
            let callable_role = usage.used_as_callee && !usage.typeof_non_callable && !instance_shaped;
            if callable_role { self.set_hint_str(param, "callback", 37); }
            if let Some(name) = field_name { self.set_hint(param, name, 48); }
            if let Some(name) = attr_name { self.set_hint(param, name, 47); }
            return;
        }
        // A name-string API slot — but a name string can't be an Instance, so a
        // contradicting instance use refuses it.
        let api_name = if usage.api_slot_conflict || instance_shaped || is_instance_typeof {
            None
        } else {
            usage.api_slot
        };
        // A string-method receiver is a string (=> the `value` hypernym, matching
        // the typeof-string tier). Refuse on a contradicting Instance use.
        let string_value = usage.string_method_seen && !instance_shaped && !is_instance_typeof;
        let numeric_role = !instance_shaped && !is_instance_typeof
            && !matches!(typeof_type, Some("string") | Some("function") | Some("table"));
        let repetition_count = numeric_role && usage.repetition_count && !usage.buffer_size;
        let buffer_size = numeric_role && usage.buffer_size && !usage.repetition_count;
        // A literal/empty-table default reveals a scalar/table type. Refuse on a
        // contradicting Instance use (an Instance param can't default to 0/{}).
        let or_default = if usage.or_default_conflict || instance_shaped || is_instance_typeof {
            None
        } else {
            usage.or_default_type
        };
        // An invoked param is a callback — the weakest GUESS, refused by any
        // contradicting scalar/Instance evidence.
        let callee = usage.used_as_callee
            && !instance_shaped
            && !matches!(
                typeof_type,
                Some("string") | Some("number") | Some("Instance")
            );

        // Array shape: `#p`, `p[1]`, `ipairs(p)` / `table.insert(p, ...)` (the
        // latter two arrive as the `list` API slot above) name a sequence
        // `list`; a bare/`pairs` iteration names an unknown collection `items`.
        // Any record-style field read, string use or scalar type refuses both
        // (a mixed shape is not a plain list).
        let scalar_typeof = matches!(typeof_type, Some("string") | Some("number"));
        let collection_shape = !instance_shaped
            && !is_instance_typeof
            && !scalar_typeof
            && !usage.string_method_seen
            && usage.string_fields_read.is_empty()
            && usage.or_default_type != Some("number")
            && usage.or_default_type != Some("string");
        let list_name = if collection_shape && (usage.length_taken || usage.numeric_indexed) {
            Some("list")
        } else if collection_shape && usage.iterated {
            Some("items")
        } else {
            None
        };
        // Instance shape from property reads. Fusion/React prop tables also
        // carry `Position`/`Size`/`Name`, so a genuinely Instance-only key
        // (`ClassName`, `Archivable`, an ancestry signal, ...) or the
        // `Name`+`Parent` pair on a never-written record is required.
        const STRONG_INSTANCE_KEYS: &[&str] = &[
            "ClassName", "Archivable", "AncestryChanged", "ChildAdded", "ChildRemoved",
            "DescendantAdded", "DescendantRemoving", "Destroying", "PrimaryPart",
            "AssemblyLinearVelocity", "AssemblyAngularVelocity", "Humanoid",
        ];
        const INSTANCE_PROPERTY_KEYS: &[&str] = &[
            "Name", "ClassName", "Position", "CFrame", "Size", "Anchored", "Transparency",
            "Visible", "Enabled", "Color", "Material", "CanCollide", "Text", "Adornee",
            "Parent", "Orientation", "Rotation", "Velocity", "Massless", "CanQuery", "CanTouch",
        ];
        let fields = &usage.string_fields_read;
        let property_reads = INSTANCE_PROPERTY_KEYS
            .iter()
            .filter(|key| fields.contains(**key))
            .count();
        let instance_fields = STRONG_INSTANCE_KEYS.iter().any(|key| fields.contains(*key))
            || (fields.contains("Parent") && property_reads >= 2)
            || (fields.contains("CFrame") && (fields.contains("Position") || fields.contains("Size")));
        let props_shape = usage.props_key_indexed && !instance_shaped && !is_instance_typeof;
        let instance_name = instance_fields
            && !scalar_typeof
            && !usage.string_method_seen
            && usage.or_default_type.is_none()
            && !usage.length_taken
            && !usage.numeric_indexed;
        // `.Keypoints` is unique to Number/ColorSequence values.
        let sequence_name = fields.contains("Keypoints") && !instance_shaped;
        // Honest hypernyms for a table-shaped param nothing more specific
        // describes: a record read through several named fields is `data`
        // (`state` once it is mutated), and anything a custom method is called
        // on is an `object`. Both sit below every typed hint. A parameter whose
        // declared type is not a table (`color: Color3`) is neither.
        let table_shape = !declared
            && !instance_shaped
            && !is_instance_typeof
            && !scalar_typeof
            && !usage.string_method_seen
            && !usage.used_as_callee
            && usage.or_default_type != Some("number")
            && usage.or_default_type != Some("string")
            && !usage.length_taken
            && !usage.numeric_indexed
            && !usage.iterated;
        let record_name = if table_shape
            && (fields.len() >= 3 || (fields.len() >= 2 && usage.field_written))
        {
            Some(if usage.field_written { "state" } else { "data" })
        } else {
            None
        };
        let object_name = table_shape && usage.custom_method_seen;

        // The immutable `usage` borrow ends here; the `set_hint` calls take
        // `&mut self`. Scores arbitrate — order below is immaterial.
        if let Some(name) = list_name {
            self.set_hint_str(param, name, 39);
        }
        if instance_name {
            self.set_hint_str(param, "instance", 40);
        }
        if props_shape {
            self.set_hint_str(param, "props", 45);
        }
        if sequence_name {
            self.set_hint_str(param, "sequence", 40);
        }
        if let Some(name) = record_name {
            self.set_hint_str(param, name, 33);
        }
        if object_name {
            self.set_hint_str(param, "object", 34);
        }
        if let Some(name) = field_name {
            self.set_hint(param, name, 48);
        }
        if let Some(name) = attr_name {
            self.set_hint(param, name, 47);
        }
        if let Some(slot) = api_name {
            self.set_hint_str(param, slot, 43);
        }
        if string_value {
            self.set_hint_str(param, "value", 40);
        }
        if repetition_count {
            self.set_hint_str(param, "count", 43);
        }
        if buffer_size {
            self.set_hint_str(param, "size", 43);
        }
        match or_default {
            Some("number") | Some("string") => self.set_hint_str(param, "value", 40),
            Some("table") => self.set_hint_str(param, "options", 41),
            _ => {}
        }
        if callee {
            self.set_hint_str(param, "callback", 37);
        }
    }

    /// Apply a name-string API-slot fact to a non-parameter local. The usage
    /// census is whole-tree, so this works even when the use occurs later or in
    /// a nested branch. As with parameter dataflow, contradictory Instance use,
    /// an Instance type guard, or disagreement between API slots suppresses the
    /// hint rather than producing a confident but false name.
    fn api_slot_local_hint(&mut self, local: &RcLocal) {
        let slot = self.usage.get(&local_ptr(local)).and_then(|usage| {
            (!usage.api_slot_conflict
                && !usage.typeof_conflict
                && !usage.instance_method_seen
                && matches!(usage.typeof_type, None | Some("string")))
            .then_some(usage.api_slot)
            .flatten()
        });
        if let Some(slot) = slot {
            // A positional API contract is stronger than the collection-name
            // singularization tier (47): `names` may describe what the strings
            // refer to, while `childName` describes what each value actually is.
            self.set_hint_str(local, slot, 50);
        }
    }

    /// Name an event callback's parameters from the event's known signature
    /// (`RunService.Heartbeat:Connect(function(dt) ... end)`). These are
    /// documented API conventions (near-deterministic), but still scored low so an
    /// existing stronger hint (e.g. an `:IsA` class word) wins.
    fn event_callback_hint(&mut self, method_call: &MethodCall) {
        if !matches!(
            method_call.method.as_str(),
            "Connect" | "Once" | "ConnectParallel"
        ) {
            return;
        }
        let RValue::Index(index) = &*method_call.value else {
            return;
        };
        let Some(event) = index_key(index) else {
            return;
        };
        let Some(signature) = crate::naming_api::roblox_event_parameters(event) else {
            return;
        };
        let Some(RValue::Closure(closure)) = method_call.arguments.first() else {
            return;
        };
        let function = closure.function.lock();
        for (i, slot) in signature.iter().enumerate() {
            let Some(name) = *slot else {
                continue;
            };
            if let Some(param) = function.parameters.get(i) {
                // The event's positional role beats a destination field (48),
                // which describes where the value is stored, not what it is.
                self.set_hint_str(param, name, 50);
            }
        }
    }

    /// Fusion's state builders call their callback with `use` and `scope`
    /// (`scope:Computed(function(use, scope) ... end)`; `ForPairs`, `ForKeys`
    /// and `ForValues` after their input, followed by the key/value). Only
    /// when the first parameter is used the way `use` is: called, nothing else.
    fn fusion_callback_hint(&mut self, method_call: &MethodCall) {
        let (position, entry): (usize, &[&'static str]) = match method_call.method.as_str() {
            "Computed" => (0, &[]),
            "ForPairs" => (1, &["key", "value"]),
            "ForKeys" => (1, &["key"]),
            "ForValues" => (1, &["value"]),
            _ => return,
        };
        let Some(RValue::Closure(closure)) = method_call.arguments.get(position) else {
            return;
        };
        let function = closure.function.lock();
        let Some(first) = function.parameters.first() else {
            return;
        };
        let called_only = self.usage.get(&local_ptr(first)).is_none_or(|usage| {
            usage.string_fields_read.is_empty() && !usage.dynamic_indexed && !usage.iterated && !usage.field_written
        });
        if !called_only {
            return;
        }
        let names = ["use", "scope"].into_iter().map(|name| (name, 46)).chain(entry.iter().map(|&name| (name, 38)));
        for (param, (name, score)) in function.parameters.iter().zip(names) {
            self.set_hint_str(param, name, score);
        }
    }

    /// Name the two parameters of a `table.sort` comparator `a`/`b`, matching the
    /// near-universal source convention for sort predicates.
    fn comparator_hint(&mut self, call: &Call) {
        let RValue::Index(index) = &*call.value else {
            return;
        };
        if index_key(index) != Some("sort") {
            return;
        }
        let RValue::Global(global) = &*index.left else {
            return;
        };
        if global.0.as_slice() != b"table" {
            return;
        }
        let Some(RValue::Closure(closure)) = call.arguments.get(1) else {
            return;
        };
        let function = closure.function.lock();
        for (i, name) in ["a", "b"].into_iter().enumerate() {
            if let Some(param) = function.parameters.get(i) {
                self.set_hint_str(param, name, 45);
            }
        }
    }

    /// Reserve `base` if free, otherwise `base2`, `base3`, ... Returns the chosen
    /// name and records it in `scope` so it can be released when that scope ends.
    fn name_is_taken(&self, name: &str, policy: ReusePolicy) -> bool {
        self.reserved.contains(name)
            || (self.dont_reuse_var
                && policy == ReusePolicy::FileUnique
                && self.used_file_names.contains(name))
    }

    fn unique(&mut self, base: &str, scope: &mut Vec<String>, policy: ReusePolicy) -> String {
        let name = if !self.name_is_taken(base, policy) {
            base.to_string()
        } else if self.dont_reuse_var && policy == ReusePolicy::FileUnique {
            let mut counter = self.next_file_suffix.get(base).copied().unwrap_or(2);
            loop {
                let candidate = crate::name_spelling::suffixed(base, counter);
                counter += 1;
                if !self.name_is_taken(&candidate, policy) {
                    self.next_file_suffix.insert(base.to_string(), counter);
                    break candidate;
                }
            }
        } else {
            let mut counter = self.next_scope_suffix.get(base).copied().unwrap_or(2);
            loop {
                let candidate = crate::name_spelling::suffixed(base, counter);
                counter += 1;
                if !self.name_is_taken(&candidate, policy) {
                    self.next_scope_suffix.insert(base.to_string(), counter);
                    break candidate;
                }
            }
        };
        self.reserved.insert(name.clone());
        if self.dont_reuse_var {
            self.used_file_names.insert(name.clone());
        }
        scope.push(name.clone());
        name
    }

    /// Release the names a scope reserved, freeing them for reuse by sibling
    /// scopes. Globals are never passed here, so they stay reserved program-wide.
    fn release(&mut self, scope: Vec<String>) {
        for name in scope {
            self.reserved.remove(&name);
            rewind_scope_suffixes(&mut self.next_scope_suffix, &name);
        }
    }

    /// How an unused declared local is spelled when it has strong evidence
    /// (see [`UnusedSpelling`]). A tuple slot, a weak or type-only name, or a
    /// generic one stays `_`.
    fn unused_spelling(&self, assign: &crate::Assign, local: &RcLocal, is_root: bool) -> UnusedSpelling {
        let ([_], [value]) = (assign.left.as_slice(), assign.right.as_slice()) else {
            return UnusedSpelling::Underscore;
        };
        let Some(hint) = self.hints.get(&local_ptr(local)) else {
            return UnusedSpelling::Underscore;
        };
        if hint.score < 50
            || hint.role != NameRole::Noun
            || is_generic_semantic_name(&hint.name)
            || is_constructor_type_name(value, &hint.name)
        {
            return UnusedSpelling::Underscore;
        }
        // A chunk's header imports: `require`, services, children and field
        // aliases.
        let header = match value {
            RValue::Call(call) | RValue::Select(Select::Call(call)) => {
                global_name(&call.value) == Some("require") && call.arguments.len() == 1
            }
            RValue::MethodCall(call) | RValue::Select(Select::MethodCall(call)) => {
                matches!(call.method.as_str(), "GetService" | "WaitForChild" | "FindFirstChild" | "FindFirstAncestor")
                    && call.arguments.first().and_then(string_literal).is_some()
            }
            RValue::Index(index) => index_key(index).is_some(),
            _ => false,
        };
        if is_root && header { UnusedSpelling::SourceSpelled } else { UnusedSpelling::Hinted }
    }

    fn unused_binding_name(&self, ptr: usize, unused: UnusedSpelling) -> Option<String> {
        let hint = self.spelled(ptr, self.hints.get(&ptr)?.name.clone());
        match unused {
            UnusedSpelling::Underscore => None,
            UnusedSpelling::SourceSpelled => Some(hint),
            UnusedSpelling::Hinted => {
                let name = format!("_{}", crate::name_spelling::strip_private(&hint));
                (!matches!(name.as_str(), "_G" | "_VERSION" | "_ENV")).then_some(name)
            }
        }
    }

    /// `value`: the value a single declaration binds the local to, if any.
    fn name_one(
        &mut self,
        local: &RcLocal,
        default_prefix: &str,
        scope: &mut Vec<String>,
        policy: ReusePolicy,
        unused: UnusedSpelling,
        value: Option<&RValue>,
    ) {
        #[cfg(test)]
        preparation_tests::note_name_owner(local);
        let ptr = local_ptr(local);
        let mut lock = local.0 .0.lock();
        if !self.named.insert(ptr) {
            if let Some(name) = &lock.0
                && name != "_"
                && self.reserved.insert(name.clone())
            {
                if self.dont_reuse_var {
                    self.used_file_names.insert(name.clone());
                }
                scope.push(name.clone());
            }
            return;
        }
        if let Some(name) = lock.source_name().map(str::to_string) {
            let spelled = self.unique(&name, scope, policy);
            lock.set_counted_name(spelled, &name);
            lock.4.name_tier = crate::NameTier::Source;
            return;
        }
        if let Some(name) = lock.0.clone()
            && is_constant_identifier(&name)
        {
            let spelled = self.unique(&name, scope, policy);
            lock.set_counted_name(spelled, &name);
            lock.4.name_tier = crate::NameTier::Evidence;
            return;
        }
        // Late irreducible-control-flow dispatchers deliberately carry semantic
        // names.  They are minted after the normal hint-gathering phase, so
        // renaming them through the default path would degrade the rare fallback
        // to opaque `vN` state variables.  Preserve the readable base while still
        // applying normal collision handling across nested dispatchers/user names.
        if let Some(name) = lock.0.clone()
            && matches!(
                name.as_str(),
                "controlFlowState" | "controlFlowJumped" | "controlFlowExit"
            )
        {
            let spelled = self.unique(&name, scope, policy);
            lock.set_counted_name(spelled, &name);
            return;
        }
        if !(self.rename || lock.0.is_none()) {
            return;
        }
        lock.4.name_tier = self.hints.get(&ptr)
            .map_or(crate::NameTier::Generated, |hint| crate::NameTier::from_priority(hint.score));
        // An unused local (its only reference is the declaration itself) is named
        // `_`, which is idiomatic and needs no uniqueness handling — UNLESS it is
        // a recovered local function (closure-bound) whose calls were inlined away
        // by the Luau -O2 compiler, which we keep named so it reads as itself,
        // or a declaration with strong evidence (`local _player = data.Player`,
        // a header `local OnEvent = Fusion.OnEvent`; see `UnusedSpelling`).
        // The script's own global `_` keeps its name: the local would shadow
        // it for every later read.
        if Arc::count(&local.0 .0) == 1 && !self.reserved.contains("_") {
            let base = if self.closure_locals.contains(&ptr) {
                self.hints.get(&ptr).map(|hint| hint.name.clone())
            } else {
                self.unused_binding_name(ptr, unused)
            };
            match base.map(crate::name_spelling::binding_spelling) {
                Some(base) => {
                    let spelled = self.unique(&base, scope, policy);
                    lock.set_counted_name(spelled, &base);
                }
                None => {
                    lock.0 = Some("_".to_string());
                    lock.4.name_tier = crate::NameTier::Generated;
                }
            }
            return;
        }
        let mut base = match self.hints.get(&ptr) {
            Some(hint) => self.spelled(ptr, hint.name.clone()),
            None => default_prefix.to_string(),
        };
        // A derived name never spells a builtin (`type` reads `kind`), but a
        // local aliasing a global is spelled as the global it holds (`local
        // type = type`): `unique` counts it past a global the script reads.
        if !value.is_some_and(|value| matches!(value, RValue::Global(global) if global.0 == base.as_bytes())) {
            base = crate::name_spelling::binding_spelling(base);
        }
        // Nested loop counters read `i`, `j`, `k`, as source spells them.
        if policy == ReusePolicy::LoopReusable
            && base == "i"
            && let Some(free) = ["i", "j", "k"].into_iter().find(|name| !self.name_is_taken(name, policy))
        {
            base = free.to_string();
        }
        let spelled = self.unique(&base, scope, policy);
        lock.set_counted_name(spelled, &base);
        // `light2` for `self._light` beside a visible `light`: the final
        // namer tries the field's own spelling `_light` before the counter.
        lock.4.private_stem = lock.4.suffix_stem != 0 && value.is_some_and(|value| reads_private_field(value, &base));
    }

    /// First pass: gather reserved globals and per-local naming hints.
    fn collect(&mut self, block: &mut Block, is_root: bool) {
        for statement in &mut block.0 {
            self.at_root = is_root;
            let mut globals: Vec<String> = Vec::new();
            // An unfused SETLIST uses the Luau table.pack builtin to retain
            // nils and multret arity. Its formatter expansion must not resolve
            // to a local that happens to receive the name `table`.
            if matches!(statement, Statement::SetList(list) if list.tail.is_some()) {
                globals.push("table".to_string());
            }
            let mut functions = Vec::new();
            statement.post_traverse_values(&mut |value| -> Option<()> {
                match value {
                    Either::Right(RValue::Literal(crate::Literal::Vector(..) | crate::Literal::VectorD(..))) => {
                        // Literal formatting introduces this builtin even when
                        // the input bytecode contains no GETGLOBAL for it.
                        globals.push(self.vector_global.to_string());
                    }
                    Either::Right(RValue::Global(global)) | Either::Left(crate::LValue::Global(global)) => {
                        match std::str::from_utf8(&global.0) {
                            Ok(name) if crate::formatter::Formatter::<std::fmt::Formatter>::is_valid_name(&global.0) => {
                                globals.push(name.to_string())
                            }
                            // A name no identifier spells prints as
                            // `getfenv(1)["name"]`: that `getfenv` must
                            // stay the global.
                            _ => globals.push("getfenv".to_string()),
                        }
                    }
                    Either::Right(RValue::Closure(closure)) => {
                        functions.push(closure.function.clone());
                    }
                    Either::Right(RValue::MethodCall(method_call))
                    | Either::Right(RValue::Select(Select::MethodCall(method_call))) => {
                        self.collect_method_usage(method_call);
                        // Connect callbacks nested in an expression (assigned, or
                        // an argument of another call); bare-statement connects are
                        // handled in the statement match below.
                        self.event_callback_hint(method_call);
                        self.fusion_callback_hint(method_call);
                    }
                    Either::Right(RValue::Call(call))
                    | Either::Right(RValue::Select(Select::Call(call))) => {
                        self.comparator_hint(call);
                    }
                    _ => {}
                }
                None
            });
            self.reserved.extend(globals);
            // A bare builder statement names `use` before its callback's body
            // is visited, as an expression-position one already is.
            if let Statement::MethodCall(method_call) = &*statement {
                self.fusion_callback_hint(method_call);
            }
            for function in functions {
                let mut function = function.lock();
                // Parameter heuristics need the whole function: a component (one
                // that renders an element) whose parameter is read as a record is
                // `props`; a parameter stored under an `onX`/`setX` field is that
                // callback.
                // Scanning for element creation is needed only for a
                // record-like parameter; do it at most once per function.
                let mut renders_element = None;
                for (index, param) in function.parameters.iter().enumerate() {
                    if self.props_param_qualifies(param)
                        && *renders_element.get_or_insert_with(|| {
                            uses_create_element(&function.body, &self.create_element_aliases)
                        })
                    {
                        self.set_hint_str(param, "props", 50);
                    }
                    self.callback_hint(param);
                    self.usage_param_hint(param);
                    // The bytecode names a type only for non-table parameters.
                    let declared = function.parameter_name_hints.get(index).is_some_and(Option::is_some);
                    self.param_dataflow_hint(param, declared);
                }
                let receiver_like = function
                    .parameters
                    .first()
                    .and_then(|p0| self.usage.get(&local_ptr(p0)))
                    .is_some_and(|usage| {
                        !usage.string_fields_read.is_empty()
                            || usage.field_written
                            || usage.instance_method_seen
                    });
                // What a function named for what it gives (`getScanRoots`)
                // returns on every path, a local of its own: `scanRoots`.
                if let Some(noun) = function.name.as_deref().and_then(helper_result_noun)
                    && let Some(returned) = only_returned_local(&function.body)
                    && !function.parameters.contains(&returned)
                {
                    self.set_hint(&returned, noun, 40);
                }
                self.receiver_like_depth += usize::from(receiver_like);
                self.collect(&mut function.body, false);
                self.receiver_like_depth -= usize::from(receiver_like);
            }

            match &*statement {
                // Bare-statement connects/sorts (`sig:Connect(fn)`,
                // `table.sort(t, fn)`): `post_traverse_values` only exposes a
                // statement's *nested* rvalues, never its own top-level call node,
                // so these must be matched at the statement level.
                Statement::MethodCall(method_call) => {
                    self.collect_method_usage(method_call);
                    self.event_callback_hint(method_call)
                }
                Statement::Call(call) => self.comparator_hint(call),
                Statement::Assign(assign) => {
                    for (right_index, rvalue) in assign.right.iter().enumerate() {
                        if right_index + 1 == assign.right.len()
                            && let RValue::Call(call) | RValue::Select(Select::Call(call)) = rvalue
                        {
                            self.apply_pcall_tuple_hints(assign, call, right_index);
                            self.apply_use_state_tuple_hints(assign, call, right_index);
                        }
                    }

                    for (index, lvalue) in assign.left.iter().enumerate() {
                        if let Some(local) = lvalue.as_local()
                            && let Some(rvalue) = assign.right.get(index)
                        {
                            let ptr = local_ptr(local);
                            let conflict = self.usage.get(&ptr).is_some_and(|u| u.incoming_parameter
                                || u.unknown_value_write || (u.assignment_sources > 1 && u.assignment_name_conflict));
                            self.children_or_result_hint(local);
                            if matches!(rvalue, RValue::Closure(_)) {
                                self.closure_locals.insert(local_ptr(local));
                                // A closure stored under an `onClose`/`setX` field
                                // takes that field's name.
                                self.callback_hint(local);
                            }
                            if let RValue::Table(table) = rvalue {
                                if is_root && assign.prefix {
                                    self.module_table_locals.insert(local_ptr(local));
                                }
                                if !conflict && let Some(hint) = table_collection_hint(table) {
                                    self.set_hint(local, hint, 90);
                                }
                                // An EMPTY table later used as a metatable
                                // (`setmetatable(_, X)`) or colon-
                                // invoked (`X:method()`) is an OOP class table; name
                                // it `class`. The empty-table gate is what makes the
                                // (otherwise broad) class signals sound — a bare `{}`
                                // that is metatable-/colon-used can only be a class.
                                // Score 36 is far below the module name (100) and
                                // collection (90), so a returned module class keeps
                                // its script-derived name.
                                //
                                // NOTE: an empty `{}` IS `is_movable_single_value`
                                // (vacuously — `.all()` over no entries), so a SINGLE-
                                // USE empty-table temp WOULD be folded by the later
                                // `inline_single_use_temps` (-1 line). Naming it `class`
                                // makes `is_generated_temp` false and suppresses that
                                // inline (+1 line). So additionally gate on it NOT being
                                // that inline shape (`reads == 1 && writes == 1 &&
                                // !captured`); a genuine class table is referenced by
                                // its metatable / method defs / return, hence always
                                // multi-use, so this never drops a real class (all 3
                                // corpus sites keep `class`).
                                let inlinable_temp = self
                                    .counts
                                    .get(&local_ptr(local))
                                    .is_some_and(|u| u.reads == 1 && u.writes == 1 && !u.captured);
                                if !conflict && table.0.is_empty()
                                    && !inlinable_temp
                                    && self.class_signal_locals.contains(&local_ptr(local))
                                {
                                    self.set_hint_str(local, "class", 36);
                                }
                            }
                            // RHS-derived naming must not fire on a
                            // `conditional_expressions` diamond temp (`local v; if c then
                            // v = A else v = B end; use(v)`): naming it makes
                            // `is_generated_temp(v)` false and suppresses the collapse to
                            // `if c then A else B` (+lines). Such a temp is exactly the
                            // pass's gate `reads == 1 && writes == 3 && !captured`
                            // (conditional_expressions.rs:99); `is_collapse_candidate`
                            // mirrors it. Naming on a *single*-reassign (`local v; v = X`,
                            // writes == 2) or any multi-read local stays enabled, so the
                            // common hoisted-init names are preserved.
                            let collapse_candidate = self.is_collapse_candidate(local_ptr(local));
                            if !collapse_candidate {
                                if let Some(hint) = instance_constructor_hint(rvalue) {
                                    self.note_instance_assignment(local, hint);
                                } else {
                                    if !is_instance_compatible_placeholder(rvalue) {
                                        self.instance_assignment_conflicts.insert(local_ptr(local));
                                    }
                                    if let Some(hint) = assignment_hint(rvalue, &self.callee_aliases) {
                                        let role = rvalue_name_role(rvalue, &hint, 0);
                                        if let Some(evidence) = &mut self.evidence {
                                            evidence.register(ptr, local.stable_id());
                                            if conflict {
                                                evidence.record(ptr, &hint, 60, self.evidence_rule, std::panic::Location::caller());
                                                evidence.invalidate(ptr, "conflicting_assignment_names");
                                            }
                                        }
                                        if !conflict {
                                            self.set_hint_ptr_with_role(ptr, hint, 60, role);
                                        }
                                    }
                                    // A dynamic FindFirstChild/WaitForChild result
                                    // has only the honest hypernym `child`. Keep it
                                    // below concrete body/type evidence (`IsA`,
                                    // collection context), and out of rvalue_hint
                                    // so nested require paths cannot leak it onto
                                    // the module export local.
                                    if !conflict && let Some(hint) = dynamic_child_lookup_rvalue_hint(rvalue) {
                                        self.set_hint(local, hint, 50);
                                    }
                                }
                                if !conflict && let RValue::Closure(closure) = rvalue
                                    && let Some(name) = closure
                                        .function
                                        .lock()
                                        .name
                                        .as_deref()
                                        .and_then(sanitize_preserve)
                                {
                                    self.set_hint(local, name, 80);
                                }
                            }
                            // §2.7 predicate/boolean naming fires only on DECLARATIONS
                            // (still prefix-gated) and additionally never on a collapse
                            // candidate.
                            if assign.prefix && !collapse_candidate && !conflict {
                                // §2.7 Layer A: a predicate-call result reads as the
                                // predicate's subject (`local v = isFoo(x)` -> `foo`).
                                // Score 60 = rvalue_hint tier; `call_hint` returns
                                // nothing for a local-function callee, so this fills the
                                // empty slot without contending with a stronger hint.
                                if let Some(name) = self.predicate_call_hint(rvalue) {
                                    self.set_hint(local, name, 60);
                                }
                                // §2.7 Layer B: a boolean field/attribute test reads as
                                // the subject (`local v = X.Field == true` -> `field`).
                                // Score 58, just below the direct rvalue_hint tier.
                                if let Some(name) = boolean_compare_hint(rvalue) {
                                    self.set_hint(local, name, 58);
                                }
                                // Factory/getter call result -> its subject
                                // (`local v = getOwnPlot()` -> `ownPlot`). Score 60 =
                                // rvalue_hint tier; `call_hint` returns nothing for a
                                // local-function callee, so this fills the empty slot.
                                if let Some(name) = self.verb_call_hint(rvalue) {
                                    // A lookup helper's hypernym (`findChild` -> `child`)
                                    // is a fallback: the name a constant argument gives
                                    // (`refine_names`) or any evidence decides first.
                                    let score = if matches!(name.as_str(), "child" | "descendant") { 20 } else { 60 };
                                    self.set_hint(local, name, score);
                                }
                                // `TweenService:Create(...)` result -> `tween`
                                // (`method_call_hint` returns nothing for `:Create`).
                                if let Some(name) = self.tween_create_hint(rvalue) {
                                    self.set_hint(local, name, 60);
                                }
                                // `use(props.Size)` -> `size`.
                                if let Some(name) = self.state_read_hint(rvalue) {
                                    self.set_hint(local, name, 56);
                                }
                                // `use(deviceScale)` -> `currentDeviceScale`.
                                if let Some(name) = self.state_value_hint(rvalue) {
                                    self.set_hint(local, name, 40);
                                }
                            }
                            if assign.prefix
                                && self.is_inlinable_temp(local)
                                && is_movable_single_value(rvalue)
                            {
                                self.movable_temp_locals.insert(local_ptr(local));
                            }
                            if assign.prefix && !collapse_candidate && !conflict {
                                self.declaration_fallback_hints(local, rvalue);
                            }
                            if !conflict { self.ref_hint(local, rvalue); }
                            // Generic guarded-lookup children get parent-qualified
                            // (`plantedSeedsClient`) rather than colliding to
                            // `client`/`client2`.
                            if !conflict && let Some((name, score)) = self.guarded_lookup_qualified_hint(rvalue)
                            {
                                self.set_hint(local, name, score);
                            }
                            // Chunk-root header aliases keep the member's
                            // PascalCase spelling, if the member's name wins.
                            if is_root
                                && assign.prefix
                                && assign.left.len() == 1
                                && assign.right.len() == 1
                                && let Some(spelling) = self.root_alias_spelling(rvalue)
                            {
                                self.root_spellings.insert(local_ptr(local), spelling);
                            }
                        }
                    }
                }
                Statement::NumericFor(numeric_for) => {
                    self.set_hint_str(&numeric_for.counter, "i", 40);
                }
                Statement::GenericFor(generic_for) => {
                    let names = iterator_names(&generic_for.right, &self.callee_aliases);
                    // The element (second) variable can be named after the
                    // collection it iterates: `for index, crop in crops`.
                    let element_name = self.collection_element_name(&generic_for.right).or_else(|| {
                        generic_for.right.first().and_then(|value| match unwrap_iter_arg(value, &self.callee_aliases) {
                            RValue::Local(local) if self.usage.get(&local_ptr(local)).is_some_and(|usage| usage.typeof_conflict) => Some("item".to_string()),
                            _ => None,
                        })
                    });
                    for (index, res_local) in generic_for.res_locals.iter().enumerate() {
                        // Loop binders are not function parameters, but they can
                        // carry the same exact API-slot dataflow. In particular,
                        // `for _, name in ipairs({...}); FindFirstChild(name)`
                        // should expose that the iterated string is a child name.
                        self.api_slot_local_hint(res_local);
                        if index == 1
                            && let Some(element_name) = &element_name
                        {
                            self.set_hint(res_local, element_name.clone(), 47);
                            continue;
                        }
                        if index == 1 && self.iterates_bare_collection(&generic_for.right) {
                            self.set_hint_str(res_local, "item", 30);
                        }
                        let base = names
                            .as_ref()
                            .and_then(|n| n.get(index).copied())
                            .unwrap_or(if index == 0 { "k" } else { "v" });
                        match base {
                            "child" | "descendant" => {
                                self.set_context_hint_str(res_local, base, 45)
                            }
                            _ => self.set_hint_str(res_local, base, 30),
                        }
                    }
                }
                _ => {}
            }

            match &*statement {
                Statement::If(r#if) => {
                    self.collect(&mut r#if.then_block.lock(), false);
                    self.collect(&mut r#if.else_block.lock(), false);
                }
                Statement::While(r#while) => self.collect(&mut r#while.block.lock(), false),
                Statement::Repeat(repeat) => self.collect(&mut repeat.block.lock(), false),
                Statement::NumericFor(numeric_for) => {
                    self.collect(&mut numeric_for.block.lock(), false)
                }
                Statement::GenericFor(generic_for) => {
                    self.collect(&mut generic_for.block.lock(), false)
                }
                _ => {}
            }
        }

        if is_root
            && let Some(module_hint) = self.module_hint.clone()
            && let Some(Statement::Return(ret)) = block.0.last()
            && let [RValue::Local(local)] = ret.values.as_slice()
            && self.module_table_locals.contains(&local_ptr(local))
        {
            self.set_hint(local, module_hint, 100);
        }
    }

    /// Second pass: assign names. Outer/earlier locals are named before the
    /// locals of nested closures so they get the shorter, lower-numbered names.
    ///
    /// Names are reserved lexically: a `Block`'s prefix-assign locals stay
    /// reserved for the whole block (and its nested scopes), then are released so
    /// sibling blocks may reuse them; a `for`'s loop variables and a closure's
    /// parameters are reserved only for their own body. Enclosing-scope names
    /// remain reserved while naming nested scopes, so an inner local can never
    /// collide with a still-visible outer local (including a captured upvalue).
    fn apply(&mut self, block: &mut Block, is_root: bool) {
        // Names reserved by prefix-assign locals declared directly in this block.
        // They remain visible until the end of the block, so release them last.
        let mut block_scope: Vec<String> = Vec::new();
        for statement in &mut block.0 {
            // Name the locals this statement declares directly into the block
            // scope BEFORE recursing into the statement's own nested scopes, so
            // the earliest declaration keeps the un-suffixed name.
            if let Statement::Assign(assign) = &*statement
                && assign.prefix
            {
                let single = assign.left.len() == assign.right.len();
                for (index, lvalue) in assign.left.iter().enumerate() {
                    if let Some(local) = lvalue.as_local() {
                        // Only an unused local (see `name_one`) needs it.
                        let unused = if Arc::count(&local.0 .0) == 1 {
                            self.unused_spelling(assign, local, is_root)
                        } else {
                            UnusedSpelling::Underscore
                        };
                        let value = assign.right.get(index).filter(|_| single);
                        self.name_one(local, "v", &mut block_scope, ReusePolicy::FileUnique, unused, value);
                    }
                }
            }

            // Closures appearing anywhere in this statement: their parameters are
            // scoped to the closure body only, so name them and apply the body in
            // a fresh scope, then release it for sibling closures to reuse.
            let mut functions = Vec::new();
            statement.post_traverse_values(&mut |value| -> Option<()> {
                if let Either::Right(RValue::Closure(closure)) = value {
                    functions.push(closure.function.clone());
                }
                None
            });
            for function in functions {
                let mut function = function.lock();
                let mut param_scope: Vec<String> = Vec::new();
                for (index, param) in function.parameters.iter().enumerate() {
                    // A bytecode type hint (`cframe`, `callback`, ...) is the
                    // weakest evidence: it fills in only when no usage-derived
                    // hint exists for the parameter. Against another type name
                    // (a caller's `Vector2.new(...)`), the declared type wins.
                    if let Some(hint) = function
                        .parameter_name_hints
                        .get(index)
                        .and_then(|hint| hint.clone())
                    {
                        if let Some(evidence) = &mut self.evidence {
                            evidence.register(local_ptr(param), param.stable_id());
                            evidence.record(local_ptr(param), &hint, TYPE_HINT_SCORE,
                                "bytecode_parameter_type_fallback", std::panic::Location::caller());
                        }
                        let slot = self.hints.entry(local_ptr(param)).or_insert(Hint {
                            name: hint.clone(),
                            score: TYPE_HINT_SCORE,
                            role: NameRole::Noun,
                        });
                        if slot.score <= TYPE_HINT_SCORE {
                            *slot = Hint { name: hint, score: TYPE_HINT_SCORE, role: NameRole::Noun };
                        }
                    }
                    self.name_one(param, "p", &mut param_scope, ReusePolicy::FileUnique, UnusedSpelling::Underscore, None);
                }
                self.apply(&mut function.body, false);
                self.release(param_scope);
            }

            // Nested blocks. A `for`'s loop variables are scoped to its body, so
            // name them into a fresh scope, apply the body, then release them so
            // sibling loops reuse `i`/`k`/`v`.
            match &*statement {
                Statement::If(r#if) => {
                    self.apply(&mut r#if.then_block.lock(), false);
                    self.apply(&mut r#if.else_block.lock(), false);
                }
                Statement::While(r#while) => self.apply(&mut r#while.block.lock(), false),
                Statement::Repeat(repeat) => self.apply(&mut repeat.block.lock(), false),
                Statement::NumericFor(numeric_for) => {
                    let mut loop_scope: Vec<String> = Vec::new();
                    self.name_one(
                        &numeric_for.counter,
                        "v",
                        &mut loop_scope,
                        ReusePolicy::LoopReusable,
                        UnusedSpelling::Underscore,
                        None,
                    );
                    self.apply(&mut numeric_for.block.lock(), false);
                    self.release(loop_scope);
                }
                Statement::GenericFor(generic_for) => {
                    let mut loop_scope: Vec<String> = Vec::new();
                    for res_local in &generic_for.res_locals {
                        self.name_one(res_local, "v", &mut loop_scope, ReusePolicy::LoopReusable, UnusedSpelling::Underscore, None);
                    }
                    self.apply(&mut generic_for.block.lock(), false);
                    self.release(loop_scope);
                }
                _ => {}
            }
        }
        self.release(block_scope);
    }
}

fn record_local_function_call(
    call: &Call,
    ptr: usize,
    parameters: usize,
    namer: &Namer,
    consensus: &mut FxHashMap<usize, ParamConsensus>,
) {
    let state = consensus.entry(ptr).or_insert_with(|| ParamConsensus {
        calls: 0,
        names: vec![None; parameters],
        valid: vec![true; parameters],
    });
    state.calls += 1;
    for index in 0..parameters {
        // A rebuilt call's literal or left-out argument says nothing about
        // the slot: Luau folded the argument into the copy, so the call
        // passes the constant the copy shows, or one inferred for it.
        let argument = call.arguments.get(index);
        if call.rebuilt.is_some() && argument.is_none_or(|argument| matches!(argument, RValue::Literal(_))) {
            continue;
        }
        let Some(name) = argument.and_then(|argument| namer.callsite_argument_name(argument)) else {
            state.valid[index] = false;
            continue;
        };
        match &mut state.names[index] {
            None => state.names[index] = Some(name),
            Some(existing) if existing.name != name.name || existing.role != name.role => state.valid[index] = false,
            Some(existing) => existing.score = existing.score.min(name.score),
        }
    }
}

/// The calls of a helper written in the source decide its parameters'
/// names; the calls the de-inliner rebuilt (whose original call sites are
/// unknown) only where it has none, and its calls of itself (passing values
/// of its own making, `deepCopy(child)`) only where it has neither.
fn collect_local_function_calls<P>(
    block: &Block,
    definitions: &FxHashMap<usize, Vec<P>>,
    namer: &Namer,
    consensus: &mut FxHashMap<usize, ParamConsensus>,
) {
    let mut rebuilt = FxHashMap::<usize, ParamConsensus>::default();
    let mut recursive = FxHashMap::<usize, ParamConsensus>::default();
    visit_local_function_calls(block, definitions, &mut |call, binder, parameters, own| {
        let votes = if own {
            &mut recursive
        } else if call.rebuilt.is_some() {
            &mut rebuilt
        } else {
            &mut *consensus
        };
        record_local_function_call(call, binder, parameters.len(), namer, votes);
    });
    for (binder, state) in rebuilt.into_iter().chain(recursive) {
        consensus.entry(binder).or_insert(state);
    }
}

/// Every call `f(...)` of a local function in `definitions`, in `block` and
/// the closures inside it, with the callee's binder and parameters, and
/// whether the call is made inside that function's own body.
fn visit_local_function_calls<P>(
    block: &Block,
    definitions: &FxHashMap<usize, Vec<P>>,
    visit: &mut impl FnMut(&Call, usize, &[P], bool),
) {
    visit_calls_inside(block, definitions, &mut Vec::new(), visit);
}

/// [`visit_local_function_calls`] within the bodies of the binders `inside`.
fn visit_calls_inside<P>(
    block: &Block,
    definitions: &FxHashMap<usize, Vec<P>>,
    inside: &mut Vec<usize>,
    visit: &mut impl FnMut(&Call, usize, &[P], bool),
) {
    for statement in &block.0 {
        if let Statement::Call(call) = statement {
            visit_local_function_call(call, definitions, inside, visit);
        }
        if let Statement::Assign(assign) = statement {
            for (index, value) in assign.right.iter().enumerate() {
                // `f = function ... end`: its body is inside `f`.
                let binder = match (assign.left.get(index), value) {
                    (Some(LValue::Local(binder)), RValue::Closure(_)) if definitions.contains_key(&local_ptr(binder)) => {
                        Some(local_ptr(binder))
                    }
                    _ => None,
                };
                inside.extend(binder);
                visit_calls_in_rvalue(value, definitions, inside, visit);
                if binder.is_some() {
                    inside.pop();
                }
            }
            for left in &assign.left {
                if let LValue::Index(index) = left {
                    visit_calls_in_rvalue(&index.left, definitions, inside, visit);
                    visit_calls_in_rvalue(&index.right, definitions, inside, visit);
                }
            }
        } else {
            crate::deinline::visit_stmt_rvalues(statement, &mut |value| {
                visit_calls_in_rvalue(value, definitions, inside, visit);
                true
            });
        }
        match statement {
            Statement::If(node) => {
                visit_calls_inside(&node.then_block.lock(), definitions, inside, visit);
                visit_calls_inside(&node.else_block.lock(), definitions, inside, visit);
            }
            Statement::While(node) => visit_calls_inside(&node.block.lock(), definitions, inside, visit),
            Statement::Repeat(node) => visit_calls_inside(&node.block.lock(), definitions, inside, visit),
            Statement::NumericFor(node) => visit_calls_inside(&node.block.lock(), definitions, inside, visit),
            Statement::GenericFor(node) => visit_calls_inside(&node.block.lock(), definitions, inside, visit),
            _ => {}
        }
    }
}

fn visit_local_function_call<P>(
    call: &Call,
    definitions: &FxHashMap<usize, Vec<P>>,
    inside: &[usize],
    visit: &mut impl FnMut(&Call, usize, &[P], bool),
) {
    if let RValue::Local(binder) = &*call.value
        && let Some(parameters) = definitions.get(&local_ptr(binder))
    {
        let ptr = local_ptr(binder);
        visit(call, ptr, parameters, inside.contains(&ptr));
    }
}

fn visit_calls_in_rvalue<P>(
    value: &RValue,
    definitions: &FxHashMap<usize, Vec<P>>,
    inside: &mut Vec<usize>,
    visit: &mut impl FnMut(&Call, usize, &[P], bool),
) {
    match value {
        RValue::Call(call) | RValue::Select(Select::Call(call)) => visit_local_function_call(call, definitions, inside, visit),
        RValue::Closure(closure) => {
            visit_calls_inside(&closure.function.lock().body, definitions, inside, visit);
            return;
        }
        _ => {}
    }
    value.visit_rvalues(&mut |child| {
        visit_calls_in_rvalue(child, definitions, inside, visit);
        true
    });
}

fn current_name(local: &RcLocal) -> Option<String> {
    local.0 .0.lock().0.clone().filter(|name| name != "_")
}

fn shadow_safe_base(name: &str) -> String {
    let base = name.trim_end_matches(|c: char| c.is_ascii_digit());
    // Collapse a *generated default* name to its prefix when re-suffixing to
    // avoid a shadow (`v12` -> `v`, `k3` -> `k`, `i2` -> `i`). Every generated
    // prefix is a single letter (`v`/`p`/`k`/`i`/`a`/`b`), so a single-char stem
    // is the reliable tell. A genuine semantic name that merely ends in a digit
    // (`color3`, `udim2`, `vector2` from the Roblox constructors) has a
    // multi-char stem and must keep its digits, or it would be re-suffixed off a
    // different, misleading stem (`color3` -> `color`/`color2`). A `== 1` test
    // (not `<= 1`) keeps an all-digit name — which `sanitize` never actually
    // emits — mapping to itself rather than to the empty string.
    if base.len() == 1 {
        base.to_string()
    } else {
        name.to_string()
    }
}

fn unique_visible_name(base: &str, visible: &FxHashMap<String, usize>) -> String {
    if !visible.contains_key(base) {
        return base.to_string();
    }
    let mut counter = 2;
    loop {
        let candidate = crate::name_spelling::suffixed(base, counter);
        if !visible.contains_key(&candidate) {
            return candidate;
        }
        counter += 1;
    }
}

fn restore_visible_names(visible: &mut FxHashMap<String, usize>, undo: &mut Vec<(String, Option<usize>)>, checkpoint: usize) {
    while undo.len() > checkpoint {
        let (name, previous) = undo.pop().unwrap();
        if let Some(ptr) = previous { visible.insert(name, ptr); }
        else { visible.remove(&name); }
    }
}

fn reserve_without_shadow(local: &RcLocal, visible: &mut FxHashMap<String, usize>, undo: &mut Vec<(String, Option<usize>)>) {
    let ptr = local_ptr(local);
    let Some(mut name) = current_name(local) else {
        return;
    };

    if visible.get(&name).is_some_and(|&existing| existing != ptr) {
        let mut lock = local.0 .0.lock();
        let base = lock.namer_stem().map_or_else(|| shadow_safe_base(&name), |(stem, _)| stem.to_string());
        let mut counter = 2;
        loop {
            let candidate = crate::name_spelling::suffixed(&base, counter);
            if !visible.contains_key(&candidate) {
                lock.set_counted_name(candidate.clone(), &base);
                name = candidate;
                break;
            }
            counter += 1;
        }
    }

    let previous = visible.insert(name.clone(), ptr);
    undo.push((name, previous));
}

fn split_reused_loop_local(
    local: &mut RcLocal,
    body: &mut Block,
    visible: &FxHashMap<String, usize>,
) {
    let ptr = local_ptr(local);
    if !visible.values().any(|&existing| existing == ptr) {
        return;
    }

    let base = current_name(local)
        .map(|name| shadow_safe_base(&name))
        .unwrap_or_else(|| "v".to_string());
    let name = unique_visible_name(&base, visible);
    let mut fresh = Local::new(None);
    fresh.set_counted_name(name, &base);
    let new_local = RcLocal::new(fresh);
    let mut map = std::collections::HashMap::new();
    map.insert(local.clone(), new_local.clone());
    crate::replace_locals::replace_locals(body, &map);
    *local = new_local;
}

fn avoid_shadowing_in_function(function: &mut crate::Function, visible: &mut FxHashMap<String, usize>, undo: &mut Vec<(String, Option<usize>)>) {
    let checkpoint = undo.len();
    for parameter in &function.parameters {
        reserve_without_shadow(parameter, visible, undo);
    }
    avoid_shadowing(&mut function.body, visible, undo);
    restore_visible_names(visible, undo, checkpoint);
}

fn avoid_shadowing(block: &mut Block, visible: &mut FxHashMap<String, usize>, undo: &mut Vec<(String, Option<usize>)>) {
    let checkpoint = undo.len();
    for statement in &mut block.0 {
        if let Statement::Assign(assign) = &*statement
            && assign.prefix
        {
            for lvalue in &assign.left {
                if let Some(local) = lvalue.as_local() {
                    reserve_without_shadow(local, visible, undo);
                }
            }
        }

        let mut functions = Vec::new();
        statement.post_traverse_values(&mut |value| -> Option<()> {
            if let Either::Right(RValue::Closure(closure)) = value {
                functions.push(closure.function.clone());
            }
            None
        });
        for function in functions {
            avoid_shadowing_in_function(&mut function.lock(), visible, undo);
        }

        match statement {
            Statement::If(r#if) => {
                avoid_shadowing(&mut r#if.then_block.lock(), visible, undo);
                avoid_shadowing(&mut r#if.else_block.lock(), visible, undo);
            }
            Statement::While(r#while) => {
                avoid_shadowing(&mut r#while.block.lock(), visible, undo)
            }
            Statement::Repeat(repeat) => avoid_shadowing(&mut repeat.block.lock(), visible, undo),
            Statement::NumericFor(numeric_for) => {
                let loop_checkpoint = undo.len();
                let mut body = numeric_for.block.lock();
                split_reused_loop_local(&mut numeric_for.counter, &mut body, visible);
                reserve_without_shadow(&numeric_for.counter, visible, undo);
                avoid_shadowing(&mut body, visible, undo);
                restore_visible_names(visible, undo, loop_checkpoint);
            }
            Statement::GenericFor(generic_for) => {
                let loop_checkpoint = undo.len();
                let mut body = generic_for.block.lock();
                for res_local in &mut generic_for.res_locals {
                    split_reused_loop_local(res_local, &mut body, visible);
                    reserve_without_shadow(res_local, visible, undo);
                }
                avoid_shadowing(&mut body, visible, undo);
                restore_visible_names(visible, undo, loop_checkpoint);
            }
            _ => {}
        }
    }
    restore_visible_names(visible, undo, checkpoint);
}

pub fn name_locals(block: &mut Block, rename: bool) {
    name_locals_with_script_name(block, rename, None);
}

pub fn name_locals_with_script_name(block: &mut Block, rename: bool, script_name: Option<&str>) {
    name_locals_with_options(block, rename, script_name, NameLocalOptions::default());
}

pub fn name_locals_with_options(
    block: &mut Block,
    rename: bool,
    script_name: Option<&str>,
    options: NameLocalOptions,
) {
    name_locals_with_evidence(block, rename, script_name, options, false);
}

/// Collect all accepted hint proposals, including losers, without retaining any
/// local ownership or changing the winner/scope/cleanup decisions.
pub fn name_locals_with_evidence(
    block: &mut Block,
    rename: bool,
    script_name: Option<&str>,
    options: NameLocalOptions,
    collect_evidence: bool,
) -> crate::naming_evidence::Report {
    name_locals_impl::<false>(block, rename, script_name, options, collect_evidence)
}

fn name_locals_impl<const REFERENCE: bool>(
    block: &mut Block, rename: bool, script_name: Option<&str>, options: NameLocalOptions,
    collect_evidence: bool,
) -> crate::naming_evidence::Report {
    let mut evidence = collect_evidence.then(crate::naming_evidence::Collector::default);
    // All these facts describe the same immutable naming input. No fact is
    // shared across pipeline phases, worker publication, or final local splits.
    #[cfg(test)]
    let preparation = if REFERENCE { reference::prepare(block, collect_evidence) }
        else { NamingPreparation::for_naming(block, collect_evidence) };
    #[cfg(not(test))]
    let preparation = NamingPreparation::for_naming(block, collect_evidence);
    let NamingPreparation { create_element_aliases, collapse_candidates, class_signal_locals,
        field_aliases, mut callee_aliases, counts, identities, definitions, invalid_definitions: _ } = preparation;
    // An alias written again may call anything.
    callee_aliases.retain(|ptr, _| counts.get(ptr).is_some_and(|usage| usage.writes == 1));
    let mut usage = FxHashMap::default();
    #[cfg(test)]
    if REFERENCE { reference::gather_usage(block, false, &create_element_aliases, &callee_aliases, &mut usage); }
    else { gather_usage(block, false, &create_element_aliases, &field_aliases, &callee_aliases, &mut usage); }
    #[cfg(not(test))]
    gather_usage(block, false, &create_element_aliases, &field_aliases, &callee_aliases, &mut usage);
    if let (Some(evidence), Some(identities)) = (&mut evidence, identities) {
        for (ptr, id) in identities { evidence.register(ptr, id); }
    }
    drop(field_aliases);
    // Carry count/size roles back through immutable scalar snapshots.
    // This names parameters only; it cannot pin an otherwise removable temp.
    for _ in 0..8 {
        let sources: Vec<_> = usage.iter().flat_map(|(ptr, fact)| {
            let stable = counts.get(ptr).is_some_and(|u| u.writes == 1);
            [
                (stable && fact.repetition_count).then_some(fact.count_role_source).flatten().map(|source| (source, false)),
                (stable && fact.buffer_size).then_some(fact.size_role_source).flatten().map(|source| (source, true)),
            ].into_iter().flatten()
        }).filter(|(source, size)| !usage.get(source).is_some_and(|fact| if *size { fact.buffer_size } else { fact.repetition_count })).collect();
        if sources.is_empty() { break; }
        for (source, size) in sources {
            let fact = usage.entry(source).or_default();
            if size { fact.buffer_size = true; } else { fact.repetition_count = true; }
        }
    }
    let mut namer = Namer {
        rename,
        dont_reuse_var: options.dont_reuse_var,
        vector_global: options.vector_spelling.global(),
        module_hint: script_name.and_then(script_module_hint),
        reserved: FxHashSet::default(),
        used_file_names: FxHashSet::default(),
        next_file_suffix: FxHashMap::default(),
        next_scope_suffix: FxHashMap::default(),
        hints: FxHashMap::default(),
        evidence,
        evidence_rule: "expression_and_usage_hint",
        context_hints: FxHashMap::default(),
        isa_families: FxHashMap::default(),
        isa_conflicts: FxHashSet::default(),
        isa_derived_hints: FxHashMap::default(),
        instance_assignment_hints: FxHashMap::default(),
        instance_assignment_conflicts: FxHashSet::default(),
        module_table_locals: FxHashSet::default(),
        named: FxHashSet::default(),
        closure_locals: FxHashSet::default(),
        usage,
        create_element_aliases,
        callee_aliases,
        counts,
        movable_temp_locals: FxHashSet::default(),
        receiver_like_depth: 0,
        at_root: false,
        collapse_candidates,
        class_signal_locals,
        root_spellings: FxHashMap::default(),
    };
    namer.collect(block, true);
    namer.usage_based_hints();
    // A parameter named after the helper it is passed to can in turn name the
    // parameters it is passed to (`_writeFrame(instance, ...)`).
    namer.evidence_rule = "parameter_of_argument";
    namer.argument_hints_from_parameters(block, &definitions);
    namer.evidence_rule = "resolved_call_consensus";
    #[cfg(test)]
    if REFERENCE { reference::interprocedural_param_hints(&mut namer, block); }
    else { namer.interprocedural_param_hints(block, &definitions); }
    #[cfg(not(test))]
    namer.interprocedural_param_hints(block, &definitions);
    // Definitions were collected while syntax was unchanged and contain only
    // numeric identities. No analysis owner reaches unused detection.
    drop(definitions);
    namer.evidence_rule = "declaration_and_type_hint";
    namer.apply(block, true);
    if rename {
        avoid_shadowing(block, &mut FxHashMap::default(), &mut Vec::new());
    }
    namer.evidence.take().map(|evidence| evidence.finish(|ptr| {
        namer.hints.get(&ptr).map(|hint| (hint.name.clone(), hint.score))
    })).unwrap_or_default()
}


