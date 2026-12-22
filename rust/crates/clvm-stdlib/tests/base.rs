//! Behavioural tests for the base standard library (stdlib_base.cpp port).

use std::cell::RefCell;
use std::rc::Rc;

use clvm_core::{CallResult, Value};
use clvm_stdlib::open_standard_libraries;
use clvm_vm::HostVM;

fn run_host(source: &str) -> (HostVM, CallResult) {
    let mut host = HostVM::new();
    open_standard_libraries(host.state_mut());
    let res = host.eval_string(source, "=test", &[]);
    (host, res)
}

fn run(source: &str) -> CallResult {
    run_host(source).1
}

fn eval(source: &str) -> Vec<Value> {
    let res = run(source);
    assert!(
        res.ok,
        "runtime error: {} {}",
        res.error_message, res.traceback
    );
    res.values
}

fn num(source: &str) -> f64 {
    match eval(source).first() {
        Some(Value::Number(n)) => *n,
        other => panic!("expected number, got {other:?}"),
    }
}

fn text(source: &str) -> String {
    let (host, res) = run_host(source);
    assert!(
        res.ok,
        "runtime error: {} {}",
        res.error_message, res.traceback
    );
    res.values
        .iter()
        .map(|v| host.state().plain_to_string(*v))
        .collect::<Vec<_>>()
        .join("\t")
}

fn boolean(source: &str) -> bool {
    match eval(source).first() {
        Some(Value::Boolean(b)) => *b,
        other => panic!("expected boolean, got {other:?}"),
    }
}

#[test]
fn print_uses_the_output_sink() {
    let captured = Rc::new(RefCell::new(String::new()));
    let sink = captured.clone();
    let mut host = HostVM::new();
    open_standard_libraries(host.state_mut());
    host.set_print_handler(Box::new(move |line| {
        sink.borrow_mut().push_str(line);
        sink.borrow_mut().push('\n');
    }));
    let res = host.eval_string("print('a', 1, true) print('b')", "=test", &[]);
    assert!(res.ok, "{}", res.error_message);
    assert_eq!(*captured.borrow(), "a\t1\ttrue\nb\n");
}

#[test]
fn type_and_typeof() {
    assert_eq!(text("return type(1)"), "number");
    assert_eq!(text("return type('x')"), "string");
    assert_eq!(text("return type(nil)"), "nil");
    assert_eq!(text("return type({})"), "table");
    assert_eq!(text("return type(print)"), "function");
    assert_eq!(text("return typeof(1)"), "number");
    // __type overrides typeof but not type.
    assert_eq!(
        text("local t = setmetatable({}, {__type = 'weird'}) return typeof(t), type(t)"),
        "weird\ttable"
    );
}

#[test]
fn tostring_and_tonumber() {
    assert_eq!(text("return tostring(1.5)"), "1.5");
    assert_eq!(text("return tostring(nil) .. tostring(true)"), "niltrue");
    assert_eq!(num("return tonumber('42')"), 42.0);
    assert_eq!(num("return tonumber(' 0x10 ')"), 16.0);
    assert_eq!(num("return tonumber('0b101')"), 5.0);
    assert_eq!(num("return tonumber('1e3')"), 1000.0);
    assert!(matches!(eval("return tonumber('nope')")[0], Value::Nil));
    assert_eq!(num("return tonumber('ff', 16)"), 255.0);
    assert_eq!(num("return tonumber('0xff', 16)"), 255.0);
    assert_eq!(num("return tonumber('-101', 2)"), -5.0);
    assert!(matches!(eval("return tonumber('12', 2)")[0], Value::Nil));
}

#[test]
fn next_pairs_and_ipairs() {
    assert_eq!(
        num("local t = {10, 20, 30} local s = 0 for _, v in pairs(t) do s += v end return s"),
        60.0
    );
    assert_eq!(
        num("local t = {10, 20, 30} local s = 0 for _, v in ipairs(t) do s += v end return s"),
        60.0
    );
    assert_eq!(
        num("local t = {a = 1, b = 2} local s = 0 for k, v in pairs(t) do s += v end return s"),
        3.0
    );
    assert!(matches!(eval("return next({})")[0], Value::Nil));
    assert_eq!(num("local k, v = next({5}) return v"), 5.0);
}

#[test]
fn select_variants() {
    assert_eq!(num("return select('#', 1, nil, 3)"), 3.0);
    assert_eq!(num("return select(2, 10, 20, 30)"), 20.0);
    assert_eq!(num("return select(-1, 10, 20, 30)"), 30.0);
    let res = run("return select(0, 10)");
    assert!(!res.ok);
    assert!(res.error_message.contains("index out of range"));
}

#[test]
fn pcall_error_and_assert() {
    assert_eq!(
        num("local ok, v = pcall(function() return 5 end) return v"),
        5.0
    );
    assert!(boolean("local ok, err = pcall(function() error('boom') end) return not ok and type(err) == 'string'"));
    assert_eq!(
        num("local ok, v = pcall(function() error({code = 7}) end) return v.code"),
        7.0
    );
    assert_eq!(num("return assert(42)"), 42.0);
    let res = run("assert(false, 'nope')");
    assert!(!res.ok);
    assert!(res.error_message.contains("nope"));
    let res = run("assert(nil)");
    assert!(!res.ok);
    assert!(res.error_message.contains("assertion failed!"));
    // xpcall handler transforms the error (level 0 keeps the message bare).
    assert_eq!(text("local ok, v = xpcall(function() error('x', 0) end, function(e) return 'handled:' .. e end) return v"), "handled:x");
}

#[test]
fn metatable_operations() {
    assert_eq!(
        num("local t = setmetatable({}, {__index = function() return 9 end}) return t.missing"),
        9.0
    );
    assert_eq!(num("local t = setmetatable({}, {__newindex = function(t, k, v) rawset(t, k, v * 2) end}) t.x = 5 return t.x"), 10.0);
    assert!(boolean("local t = {} return getmetatable(t) == nil"));
    assert!(boolean(
        "local t = {} local mt = {} setmetatable(t, mt) return getmetatable(t) == mt"
    ));
    assert!(boolean(
        "local t = setmetatable({}, {__metatable = 'locked'}) return getmetatable(t) == 'locked'"
    ));
    let res = run("local t = setmetatable({}, {__metatable = 'locked'}) setmetatable(t, {})");
    assert!(!res.ok);
    assert!(res
        .error_message
        .contains("cannot change a protected metatable"));
    assert_eq!(
        num("local t = {1, 2, 3} return #getmetatable(setmetatable(t, {})) == 0 and 1"),
        1.0
    );
    assert_eq!(
        num("local t = setmetatable({}, {__index = {a = 4}}) return t.a"),
        4.0
    );
    assert_eq!(num("local t = setmetatable({}, {__index = setmetatable({}, {__index = {a = 5}})}) return t.a"), 5.0);
}

#[test]
fn raw_operations() {
    assert!(matches!(
        eval(
            "local t = setmetatable({}, {__index = function() return 1 end}) return rawget(t, 'x')"
        )[0],
        Value::Nil
    ));
    assert!(boolean("local t = setmetatable({}, {__newindex = function() error('no') end}) rawset(t, 'x', 1) return t.x == 1"));
    assert!(boolean("return rawequal(1, 1) and not rawequal(1, 2)"));
    assert_eq!(num("return rawlen({1, 2, 3})"), 3.0);
}

#[test]
fn getfenv_and_setfenv() {
    assert_eq!(num("local function f() local env = getfenv(1) return env._VERSION ~= nil and 1 or 0 end return f()"), 1.0);
    assert_eq!(
        num("local function f() setfenv(1, {x = 11}) return x end return f()"),
        11.0
    );
}

#[test]
fn newproxy_and_userdata() {
    assert!(boolean("local p = newproxy() return type(p) == 'userdata'"));
    assert!(boolean(
        "local p = newproxy(true) local mt = getmetatable(p) return type(mt) == 'table'"
    ));
    assert!(boolean("local p = newproxy(true) getmetatable(p).__index = {x = 3} local q = newproxy(p) return getmetatable(q) == getmetatable(p)"));
    let res = run("newproxy(1)");
    assert!(!res.ok);
    assert!(res.error_message.contains("bad argument #1 to 'newproxy'"));
}

#[test]
fn collectgarbage_and_gcinfo() {
    assert_eq!(num("return collectgarbage()"), 0.0);
    assert!(num("return collectgarbage('count')") >= 0.0);
    assert!(num("return gcinfo()") >= 0.0);
}

#[test]
fn table_create_and_insert_remove() {
    assert_eq!(num("local t = table.create(3, 7) return #t + t[2]"), 10.0);
    assert_eq!(num("local t = {1, 2} table.insert(t, 3) return #t"), 3.0);
    assert_eq!(
        num("local t = {1, 3} table.insert(t, 2, 2) return t[1] + t[2] + t[3]"),
        6.0
    );
    assert_eq!(num("local t = {1, 2, 3} return table.remove(t)"), 3.0);
    assert_eq!(num("local t = {1, 2, 3} return table.remove(t, 1)"), 1.0);
    assert_eq!(
        num("local t = {1, 2, 3} table.remove(t, 1) return t[1] + t[2]"),
        5.0
    );
    assert!(matches!(eval("return table.remove({})")[0], Value::Nil));
    let res = run("table.insert({}, 5, 1)");
    assert!(!res.ok);
    assert!(res.error_message.contains("position out of bounds"));
}

#[test]
fn table_concat_and_sort() {
    assert_eq!(text("return table.concat({'a', 'b', 'c'}, '-')"), "a-b-c");
    assert_eq!(text("return table.concat({1, 2, 3}, ',')"), "1,2,3");
    assert_eq!(
        text("return table.concat({'a', 'b', 'c'}, ',', 2, 3)"),
        "b,c"
    );
    let res = run("table.concat({{}}, ',')");
    assert!(!res.ok);
    assert!(res
        .error_message
        .contains("invalid value (table) at index 1"));

    assert_eq!(
        text("local t = {3, 1, 2} table.sort(t) return table.concat(t, ',')"),
        "1,2,3"
    );
    assert_eq!(text("local t = {3, 1, 2} table.sort(t, function(a, b) return a > b end) return table.concat(t, ',')"), "3,2,1");
    // The comparator error propagates out of the sort.
    let res = run("table.sort({1, 2}, function() error('cmp') end)");
    assert!(!res.ok);
}

#[test]
fn table_move_find_clear_pack_unpack() {
    assert_eq!(
        text("local t = {1, 2, 3} table.move(t, 1, 3, 2) return table.concat(t, ',')"),
        "1,1,2,3"
    );
    assert_eq!(num("local t = {5, 6} return table.find(t, 6)"), 2.0);
    assert!(matches!(
        eval("return table.find({5, 6}, 7)")[0],
        Value::Nil
    ));
    assert_eq!(num("local t = {1, 2} table.clear(t) return #t"), 0.0);
    assert_eq!(num("local t = table.pack(1, nil, 3) return t.n"), 3.0);
    assert_eq!(num("local a, b = table.unpack({7, 8}) return a + b"), 15.0);
    assert_eq!(num("local a, b = unpack({7, 8}) return a + b"), 15.0);
    assert_eq!(num("return table.getn({1, 2, 3})"), 3.0);
    assert_eq!(num("return table.maxn({[10] = 1, [3] = 2})"), 10.0);
}

#[test]
fn table_freezing() {
    assert!(boolean(
        "local t = {} table.freeze(t) return table.isfrozen(t)"
    ));
    let res = run("local t = {} table.freeze(t) t.x = 1");
    assert!(!res.ok);
    assert!(res.error_message.contains("readonly"));
    let res = run("local t = setmetatable({}, {__metatable = 1}) table.freeze(t)");
    assert!(!res.ok);
    assert!(res.error_message.contains("protected metatable"));
    assert_eq!(
        num("local t = {a = 1} local c = table.clone(t) c.a = 2 return t.a"),
        1.0
    );
}

#[test]
fn table_foreach_variants() {
    assert_eq!(
        num("local s = 0 table.foreach({1, 2, 3}, function(k, v) s += v end) return s"),
        6.0
    );
    assert_eq!(
        num("local s = 0 table.foreachi({1, 2, 3}, function(k, v) s += v end) return s"),
        6.0
    );
    assert_eq!(
        num("return table.foreach({1, 2, 3}, function(k, v) if v == 2 then return v end end)"),
        2.0
    );
}

#[test]
fn math_library() {
    assert_eq!(num("return math.abs(-3)"), 3.0);
    assert_eq!(num("return math.floor(3.7)"), 3.0);
    assert_eq!(num("return math.ceil(3.2)"), 4.0);
    assert_eq!(num("return math.sqrt(16)"), 4.0);
    assert_eq!(num("return math.max(1, 9, 4)"), 9.0);
    assert_eq!(num("return math.min(1, 9, 4)"), 1.0);
    assert_eq!(num("return math.clamp(5, 1, 3)"), 3.0);
    assert_eq!(num("return math.sign(-2)"), -1.0);
    assert_eq!(num("return math.round(2.5)"), 3.0);
    assert_eq!(num("return math.lerp(0, 10, 0.5)"), 5.0);
    assert_eq!(num("return math.map(5, 0, 10, 0, 100)"), 50.0);
    assert_eq!(num("return math.fmod(7, 4)"), 3.0);
    assert_eq!(num("local m, e = math.frexp(8) return m * 2 ^ e"), 8.0);
    assert_eq!(num("return math.ldexp(0.5, 4)"), 8.0);
    assert_eq!(num("local i, f = math.modf(3.25) return i + f"), 3.25);
    assert_eq!(num("return math.log(8, 2)"), 3.0);
    assert_eq!(num("return math.atan(1, 1)"), std::f64::consts::FRAC_PI_4);
    assert_eq!(num("return math.deg(math.pi)"), 180.0);
    assert!(boolean("return math.isnan(0/0)"));
    assert!(boolean("return math.isinf(1/0)"));
    assert!(boolean("return math.isfinite(1)"));
}

#[test]
fn math_random_is_deterministic_after_seed() {
    let a = text("math.randomseed(123) return tostring(math.random()) .. ':' .. tostring(math.random(10)) .. ':' .. tostring(math.random(5, 10))");
    let b = text("math.randomseed(123) return tostring(math.random()) .. ':' .. tostring(math.random(10)) .. ':' .. tostring(math.random(5, 10))");
    assert_eq!(a, b);
    let first = text("math.randomseed(1) return tostring(math.random())");
    let second = text("math.randomseed(2) return tostring(math.random())");
    assert_ne!(first, second);
    assert_eq!(num("math.randomseed(1) return math.random(1)"), 1.0);
}

#[test]
fn math_noise_is_stable() {
    let a = num("return math.noise(1.5, 2.5, 3.5)");
    let b = num("return math.noise(1.5, 2.5, 3.5)");
    assert_eq!(a, b);
    assert!(a.abs() <= 1.5);
    assert_eq!(
        num("return math.noise(0, 0, 0)"),
        num("return math.noise(0)")
    );
}

#[test]
fn coroutine_lifecycle() {
    assert_eq!(text("local co = coroutine.create(function(a, b) local c = coroutine.yield(a + b) return c * 2 end) local ok, sum = coroutine.resume(co, 3, 4) local ok2, doubled = coroutine.resume(co, 10) return sum .. ':' .. doubled"), "7:20");
    assert!(boolean("local co = coroutine.create(function() end) coroutine.resume(co) return coroutine.status(co) == 'dead'"));
    assert!(boolean(
        "local co = coroutine.create(function() end) return coroutine.status(co) == 'suspended'"
    ));
    assert!(boolean("local co = coroutine.create(function() coroutine.yield() end) coroutine.resume(co) return coroutine.status(co) == 'suspended'"));
    // Resuming a dead coroutine reports an error tuple.
    assert!(boolean("local co = coroutine.create(function() end) coroutine.resume(co) local ok, err = coroutine.resume(co) return not ok and err:find('dead') ~= nil"));
    assert!(boolean("local w = coroutine.wrap(function(x) coroutine.yield(x + 1) return x + 2 end) return w(10) == 11 and w() == 12"));
    assert!(boolean("local co = coroutine.create(function() coroutine.yield() end) coroutine.resume(co) coroutine.close(co) return coroutine.status(co) == 'dead'"));
}

#[test]
fn coroutine_running_and_isyieldable() {
    assert!(boolean(
        "local co, isMain = coroutine.running() return isMain"
    ));
    assert!(boolean("local isMain = select(2, coroutine.running()) return not coroutine.isyieldable() or isMain"));
    assert!(boolean(
        "local w = coroutine.wrap(function() return coroutine.isyieldable() end) return w()"
    ));
}

#[test]
fn coroutine_finally_callbacks() {
    assert_eq!(text("local log = '' local co = coroutine.create(function() coroutine.yield() end) coroutine.finally(co, function(status) log = status end) coroutine.resume(co) coroutine.close(co) return log"), "cancelled");
    assert_eq!(text("local log = '' local co = coroutine.create(function() coroutine.yield() end) coroutine.finally(co, function(status) log = status end) coroutine.resume(co) coroutine.resume(co) return log"), "finished");
}

#[test]
fn task_library_basics() {
    assert_eq!(num("task.spawn(function() end) return 1"), 1.0);
    assert_eq!(
        num("local x = 0 task.defer(function() x = 5 end) while #task == nil do end return x"),
        0.0
    );
    assert_eq!(num("return task.wait(0)"), 0.0);
    assert_eq!(
        num("local t = task.delay(0.5, function() end) return type(t) == 'thread' and 1 or 0"),
        1.0
    );
    assert_eq!(
        num("local co = task.spawn(function() coroutine.yield() end) task.cancel(co) return 1"),
        1.0
    );
    let res = run("task.cancel(1)");
    assert!(!res.ok);
    assert!(res.error_message.contains("thread expected"));
}

#[test]
fn task_scheduler_runs_delayed_work() {
    // task.wait from the main thread drains the scheduler up to the due time.
    let elapsed = num("local x = 0 task.defer(function() x = 1 end) task.wait(0.1) return x");
    assert_eq!(elapsed, 1.0);
    let waited = num("return task.wait(0.25)");
    assert!((waited - 0.25).abs() < 1e-9, "waited {waited}");
}
