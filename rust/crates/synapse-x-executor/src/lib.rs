                                                                                   
   
                                                                   
                                                                             
                                                                             

#![allow(non_snake_case)]

mod communication;
mod logging;
mod native;
mod renderer;
mod scheduler;
mod scripts;
use synapse_x_native_core::hardware;

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::sync::atomic::Ordering as AtomicOrdering;

                                                                          
                                                                               
const ENV_SOURCE: &str = include_str!(concat!(env!("OUT_DIR"), "/init.lua"));
const BOOTSTRAP_MARKER: &str = "-- @section bootstrap";
const PRELUDE_MARKER: &str = "-- @section prelude";
const POST_HTTP_MARKER: &str = "-- @section post-http";
const HTTPGET_GUARD_MARKER: &str = "-- @section httpget-guard";
const RUNTIME_WRAPPERS_MARKER: &str = "-- @section runtime-wrappers";

static PRELUDE_BYTECODE: OnceLock<Result<Vec<u8>, String>> = OnceLock::new();
static BOOTSTRAP_BYTECODE: OnceLock<Result<Vec<Vec<u8>>, String>> = OnceLock::new();
static POST_HTTP_BYTECODE: OnceLock<Result<Vec<u8>, String>> = OnceLock::new();
static HTTPGET_GUARD_BYTECODE: OnceLock<Result<Vec<u8>, String>> = OnceLock::new();
static HARDWARE_ID_BYTECODE: OnceLock<Result<Vec<u8>, String>> = OnceLock::new();
static RUNTIME_WRAPPER_BYTECODE: OnceLock<Result<HashMap<&'static str, Vec<u8>>, String>> = OnceLock::new();
static ENV_SESSION: Mutex<Option<u64>> = Mutex::new(None);
static ENV_PROGRESS: Mutex<Option<(u64, u8)>> = Mutex::new(None);
static SKIP_ENVIRONMENT: AtomicBool = AtomicBool::new(false);
pub(crate) const ENVIRONMENT_STAGE_COUNT: u8 = 15;

const RUNTIME_WRAPPER_NAMES: &[&str] = &[
    "actor.WRAPPER",
    "callback.WRAPPER",
    "click.WRAPPER",
    "console.WRAPPER",
    "crypto.WRAPPER",
    "debug.WRAPPER",
    "drawing.WRAPPER",
    "extensions.WRAPPER",
    "fflag.WRAPPER",
    "fpscap.WRAPPER",
    "fs.LISTFILES_WRAPPER",
    "fs.LOADSTRING_WRAPPER",
    "function_hash.WRAPPER",
    "hidden.WRAPPER",
    "hook.WRAPPER",
    "http.WRAPPER",
    "identity.WRAPPER",
    "interaction.WRAPPER",
    "metamethod.WRAPPER",
    "misc.WRAPPER",
    "origin.WRAPPER",
    "os.WRAPPER",
    "proto_hook.WRAPPER",
    "replication.WRAPPER",
    "regex.WRAPPER",
    "script_bytecode.WRAPPER",
    "signal.WRAPPER",
    "teleport.WRAPPER",
    "websocket.WRAPPER",
];

pub fn set_skip_environment(enabled: bool) {
    SKIP_ENVIRONMENT.store(enabled, AtomicOrdering::SeqCst);
}

pub(crate) fn environment_skipped() -> bool {
    SKIP_ENVIRONMENT.load(AtomicOrdering::SeqCst)
}

fn environment_section(start: &str, end: Option<&str>) -> Result<&'static str, String> {
    let (_, after_start) = ENV_SOURCE.split_once(start)
        .ok_or_else(|| format!("init.lua is missing {start}"))?;
    let section = match end {
        Some(end) => after_start.split_once(end)
            .map(|(section, _)| section)
            .ok_or_else(|| format!("init.lua is missing {end}"))?,
        None => after_start,
    };
    let section = section.trim();
    if section.is_empty() { return Err(format!("init.lua has an empty {start} section")); }
    Ok(section)
}

fn bootstrap_bytecode() -> Result<&'static [Vec<u8>], String> {
    match BOOTSTRAP_BYTECODE.get_or_init(|| {
        let source = environment_section(BOOTSTRAP_MARKER, Some(PRELUDE_MARKER))?;
        let chunks = source.split("-- @chunk").skip(1)
            .map(scripts::luau::compile).collect::<Result<Vec<_>, _>>()?;
        if chunks.len() != 4 { return Err(format!("expected four bootstrap chunks, got {}", chunks.len())); }
        Ok(chunks)
    }) {
        Ok(bytecode) => Ok(bytecode.as_slice()),
        Err(error) => Err(error.clone()),
    }
}

fn prelude_bytecode() -> Result<&'static [u8], String> {
    match PRELUDE_BYTECODE.get_or_init(||
        environment_section(PRELUDE_MARKER, Some(POST_HTTP_MARKER)).and_then(scripts::luau::compile)) {
        Ok(bytecode) => Ok(bytecode.as_slice()),
        Err(error) => Err(error.clone()),
    }
}

fn post_http_bytecode() -> Result<&'static [u8], String> {
    match POST_HTTP_BYTECODE.get_or_init(||
        environment_section(POST_HTTP_MARKER, Some(HTTPGET_GUARD_MARKER)).and_then(scripts::luau::compile)) {
        Ok(bytecode) => Ok(bytecode.as_slice()),
        Err(error) => Err(error.clone()),
    }
}

pub(crate) fn httpget_guard_source() -> Result<&'static str, String> {
    environment_section(HTTPGET_GUARD_MARKER, Some(RUNTIME_WRAPPERS_MARKER))
}

// Runtime wrappers and the prelude define their closures with this environment
// as their upvalue environment. The script view stays stock-shaped: Luraph v15
// hashes every own key of getfenv() into its stage key, and Roblox hands out a
// nearly empty view whose metatable falls through to the globals. Executor
// names therefore live on the shared executor table and resolve through
// __index, print/warn patch the game environment in place (so
// getrenv().print == print), and game script threads still fall through to the
// untouched game environment.
const ENVIRONMENT_FINALIZE_SOURCE: &str = r#"
local senv = getfenv(0)
local genv = getgenv()
local renv = getrenv()
assert(type(senv) == "table" and type(genv) == "table" and type(renv) == "table",
    "environment finalize requires script, executor and game tables")
for key, value in next, senv do
    if key ~= "script" then
        rawset(genv, key, value)
        rawset(senv, key, nil)
    end
end
-- Console print/warn keep the original Roblox C closures as their public
-- identity: hook the game functions in place and hand the wrapper a private
-- original clone so logging never recurses and closure classification stays
-- standard.
local console_hook = rawget(genv, "__synx_console_hook_raw")
local originals = rawget(genv, "__synx_console_originals")
local rooted_wrappers = rawget(genv, "__synx_console_wrappers")
if type(rooted_wrappers) ~= "table" then
    rooted_wrappers = {}
    rawset(genv, "__synx_console_wrappers", rooted_wrappers)
end
for _, name in ipairs({"print", "warn"}) do
    local wrapper = rawget(senv, name)
    if wrapper == nil then wrapper = rawget(genv, name) end
    local target = rawget(renv, name)
    if type(wrapper) == "function" and type(target) == "function" then
        assert(type(console_hook) == "function", "console hook backend is unavailable")
        local old = console_hook(target, wrapper)
        assert(old ~= nil, "could not install console " .. name .. " hook")
        if type(originals) == "table" then originals[name] = old end
        -- The native hook table holds raw closure pointers only; keep the Lua
        -- replacements alive in a GC-visible table so collection cannot turn
        -- print/warn into dangling callbacks.
        rooted_wrappers[name] = wrapper
    end
    rawset(genv, name, nil)
    rawset(senv, name, nil)
end
-- Async user callbacks run on Roblox scheduler threads; guard them so uncaught
-- errors reach the executor console instead of disappearing into the game log.
local raw_task = task
if type(raw_task) == "table" and type(raw_task.spawn) == "function" then
    local function __synx_clean_async_trace(traced, message)
        if type(traced) ~= "string" or #traced == 0 then return message end
        local kept = {}
        local first = true
        for line in string.gmatch(traced, "[^\r\n]+") do
            if first then
                kept[#kept + 1] = line
                first = false
            elseif string.sub(line, 1, 5) ~= "synx_"
                and string.sub(line, 1, 9) ~= "__synx_"
                and string.sub(line, 1, 7) ~= "elixir_"
                and not string.find(line, "function __synx_", 1, true)
                and not string.find(line, "function synx_", 1, true) then
                kept[#kept + 1] = line
            end
        end
        if #kept == 0 then return message end
        return table.concat(kept, "\n")
    end
    local function __synx_task_error_handler(reason)
        local message = "unknown error"
        local ok_text, text = pcall(tostring, reason)
        if ok_text and type(text) == "string" and #text > 0 then message = text end
        local trace = message
        local dbg = debug
        if type(dbg) == "table" and type(dbg.traceback) == "function" then
            local ok_trace, traced = pcall(dbg.traceback, message, 2)
            if ok_trace and type(traced) == "string" and #traced > 0 then
                trace = __synx_clean_async_trace(traced, message)
            end
        end
        -- Always record: the UI persists the error ring to errors.log even
        -- while its console is off. The helper forwards to Roblox's console
        -- exactly once when the UI console is off.
        local report = rawget(getgenv(), "__synx_report_error_raw")
        if type(report) == "function" then
            pcall(report, "runtime", "Synapse X User Script", message, trace)
        else
            local native = rawget(getgenv(), "__synx_report_script_error_raw")
            local reported = false
            if type(native) == "function" then
                reported = pcall(native, "runtime", "Synapse X User Script", message, trace)
            end
            local console_on = true
            local enabled = rawget(getgenv(), "__synx_console_enabled_raw")
            if type(enabled) == "function" then
                local ok_on, on = pcall(enabled)
                if ok_on and on == false then console_on = false end
            end
            if not reported or not console_on then
                pcall(warn, "[Synapse X] Runtime Error\n" .. trace)
            end
        end
        return trace
    end
    local function __synx_task_guard(fn)
        return function(...)
            xpcall(fn, __synx_task_error_handler, ...)
            return nil
        end
    end
    local task_proxy = {}
    local copied = pcall(function()
        for key, value in pairs(raw_task) do task_proxy[key] = value end
    end)
    if copied then
        task_proxy.spawn = newcclosure(function(fn, ...)
            if type(fn) ~= "function" then return raw_task.spawn(fn, ...) end
            return raw_task.spawn(__synx_task_guard(fn), ...)
        end, "spawn")
        task_proxy.defer = newcclosure(function(fn, ...)
            if type(fn) ~= "function" then return raw_task.defer(fn, ...) end
            return raw_task.defer(__synx_task_guard(fn), ...)
        end, "defer")
        task_proxy.delay = newcclosure(function(duration, fn, ...)
            if type(fn) ~= "function" then return raw_task.delay(duration, fn, ...) end
            return raw_task.delay(duration, __synx_task_guard(fn), ...)
        end, "delay")
        rawset(genv, "task", task_proxy)
    end
end
"#;

fn environment_finalize_bytecode() -> Result<Vec<u8>, String> {
    scripts::luau::compile(ENVIRONMENT_FINALIZE_SOURCE)
}

                                                                
pub(crate) fn runtime_wrapper_source(name: &str) -> &'static str {
    let (_, source) = ENV_SOURCE.split_once(RUNTIME_WRAPPERS_MARKER)
        .expect("init.lua is missing its runtime-wrappers section");
    let marker = format!("\n-- @wrapper {name}\n");
    let (_, source) = source.split_once(&marker)
        .unwrap_or_else(|| panic!("init.lua is missing runtime wrapper {name}"));
    let source = source.split_once("\n-- @wrapper ")
        .map_or(source, |(section, _)| section).trim();
    assert!(!source.is_empty(), "init.lua runtime wrapper {name} is empty");
    source
}

fn httpget_guard_bytecode() -> Result<&'static [u8], String> {
    match HTTPGET_GUARD_BYTECODE.get_or_init(|| httpget_guard_source().and_then(scripts::luau::compile)) {
        Ok(bytecode) => Ok(bytecode.as_slice()),
        Err(error) => Err(error.clone()),
    }
}

fn hardware_id_bytecode() -> Result<&'static [u8], String> {
    match HARDWARE_ID_BYTECODE.get_or_init(|| {
        let uuid = hardware::system_uuid().map_err(|error| format!("gethwid unavailable: {error}"))?;
        scripts::luau::compile(&format!("function gethwid() return \"{uuid}\" end"))
    }) {
        Ok(bytecode) => Ok(bytecode.as_slice()),
        Err(error) => Err(error.clone()),
    }
}

pub(crate) fn runtime_wrapper_bytecode(name: &str) -> Result<&'static [u8], String> {
    match RUNTIME_WRAPPER_BYTECODE.get_or_init(|| {
        RUNTIME_WRAPPER_NAMES.iter().map(|&name| {
            scripts::luau::compile(runtime_wrapper_source(name))
                .map(|bytecode| (name, bytecode))
                .map_err(|error| format!("{name}: {error}"))
        }).collect()
    }) {
        Ok(wrappers) => wrappers.get(name).map(Vec::as_slice)
            .ok_or_else(|| format!("unknown runtime wrapper {name}")),
        Err(error) => Err(error.clone()),
    }
}

                                                                                 
pub(crate) fn prewarm_environment_bytecode() -> Result<(), String> {
    let started = std::time::Instant::now();
    let warm = matches!(RUNTIME_WRAPPER_BYTECODE.get(), Some(Ok(_)));
    bootstrap_bytecode()?;
    hardware_id_bytecode()?;
    prelude_bytecode()?;
    post_http_bytecode()?;
    httpget_guard_bytecode()?;
    if !warm {
        for &name in RUNTIME_WRAPPER_NAMES {
            runtime_wrapper_bytecode(name)?;
        }
    }
    // Every execute request comes through here; once the bytecode is warm the
    // only real work is the log write, so report preparation only when it ran.
    if !warm {
        logging::trace::info(&format!("environment bytecode prepared off VM thread in {} ms",
            started.elapsed().as_millis()));
    }
    Ok(())
}

fn run_chunk(bytecode: &[u8], chunk: &str) -> Result<String, String> {
    let outcome = guest::exec::execute_bytecode(bytecode, chunk, guest::exec::active_mode());
    logging::trace::notes(chunk, &outcome.notes);
    if outcome.ok {
        Ok(outcome.returned)
    } else {
        Err(outcome.diagnostic)
    }
}

                                                                             
                                                     
pub fn probe_layout() -> String {
    let bytecode = match scripts::luau::compile("return 1") {
        Ok(chunk) => chunk,
        Err(error) => return format!("compile failed: {error}"),
    };
    guest::exec::probe_load(&bytecode, "synx_probe")
}

                                                                             
                                                                              
pub fn ensure_environment() -> Result<bool, String> {
    let mut changed = false;
    for stage in 1..=ENVIRONMENT_STAGE_COUNT {
        changed |= ensure_environment_stage(stage)?;
    }
    Ok(changed)
}

fn should_run_environment_stage(installed: Option<u64>, progress: Option<(u64, u8)>,
    generation: u64, stage: u8) -> Result<bool, String> {
    if !(1..=ENVIRONMENT_STAGE_COUNT).contains(&stage) {
        return Err(format!("invalid environment stage {stage}"));
    }
    if installed == Some(generation) { return Ok(false); }
    let completed = progress.filter(|(saved_generation, _)| *saved_generation == generation)
        .map_or(0, |(_, completed)| completed);
    if stage <= completed { return Ok(false); }
    if stage != completed + 1 {
        return Err(format!("environment stage {stage} requires stage {} in the same session", completed + 1));
    }
    Ok(true)
}

fn environment_stage_pending(generation: u64, stage: u8) -> Result<bool, String> {
    let installed = *ENV_SESSION.lock().unwrap_or_else(|p| p.into_inner());
    let progress = *ENV_PROGRESS.lock().unwrap_or_else(|p| p.into_inner());
    should_run_environment_stage(installed, progress, generation, stage)
}

#[cfg(test)]
mod latency {
    use super::*;
    use std::hint::black_box;
    use std::time::Instant;

    const ITERATIONS: usize = 100;

    #[test]
    #[ignore = "latency benchmark; run with --ignored --nocapture --test-threads=1"]
    fn latency_environment_stage_check() {
        let generation = 7u64;
        *ENV_SESSION.lock().unwrap_or_else(|p| p.into_inner()) = Some(generation);
        *ENV_PROGRESS.lock().unwrap_or_else(|p| p.into_inner()) = None;
        for stage in 1..=ENVIRONMENT_STAGE_COUNT {
            assert!(!environment_stage_pending(generation, stage).expect("installed stage"));
        }
        let mut samples = Vec::with_capacity(ITERATIONS);
        for _ in 0..ITERATIONS {
            let started = Instant::now();
            for stage in 1..=ENVIRONMENT_STAGE_COUNT {
                black_box(environment_stage_pending(generation, stage).expect("installed stage"));
            }
            samples.push(started.elapsed().as_nanos());
        }
        *ENV_SESSION.lock().unwrap_or_else(|p| p.into_inner()) = None;
        samples.sort_unstable();
        println!(
            "environment_stage_check stages={} median_us={:.3} min_us={:.3}",
            ENVIRONMENT_STAGE_COUNT,
            samples[ITERATIONS / 2] as f64 / 1000.0,
            samples[0] as f64 / 1000.0,
        );
    }

    #[test]
    #[ignore = "latency benchmark; run with --ignored --nocapture --test-threads=1"]
    fn latency_prewarm_steady_state() {
        let log = std::env::temp_dir().join("synx-latency-prewarm.log");
        std::env::set_var("ELIXIR_EXEC_LOG", &log);
        logging::trace::init("latency benchmark");
        prewarm_environment_bytecode().expect("initial prewarm");
        let mut samples = Vec::with_capacity(ITERATIONS);
        for _ in 0..ITERATIONS {
            let started = Instant::now();
            prewarm_environment_bytecode().expect("steady prewarm");
            samples.push(started.elapsed().as_nanos());
        }
        samples.sort_unstable();
        println!(
            "prewarm_steady_state wrappers={} median_us={:.3} min_us={:.3}",
            RUNTIME_WRAPPER_NAMES.len(),
            samples[ITERATIONS / 2] as f64 / 1000.0,
            samples[0] as f64 / 1000.0,
        );
    }

    #[test]
    #[ignore = "latency benchmark; run with --ignored --nocapture --test-threads=1"]
    fn latency_trace_info_line() {
        let log = std::env::temp_dir().join("synx-latency-trace.log");
        std::env::set_var("ELIXIR_EXEC_LOG", &log);
        logging::trace::init("latency benchmark");
        let mut samples = Vec::with_capacity(ITERATIONS);
        for _ in 0..ITERATIONS {
            let started = Instant::now();
            logging::trace::info(&format!(
                "environment bytecode prepared off VM thread in {} ms",
                started.elapsed().as_millis()
            ));
            samples.push(started.elapsed().as_nanos());
        }
        samples.sort_unstable();
        println!(
            "trace_info_formatted median_us={:.3} min_us={:.3}",
            samples[ITERATIONS / 2] as f64 / 1000.0,
            samples[0] as f64 / 1000.0,
        );
    }

    #[test]
    #[ignore = "latency benchmark; run with --ignored --nocapture --test-threads=1"]
    fn latency_wrapper_lookup_loop() {
        prewarm_environment_bytecode().expect("initial prewarm");
        let mut samples = Vec::with_capacity(ITERATIONS);
        for _ in 0..ITERATIONS {
            let started = Instant::now();
            for &name in RUNTIME_WRAPPER_NAMES {
                black_box(runtime_wrapper_bytecode(name).expect("warm wrapper"));
            }
            samples.push(started.elapsed().as_nanos());
        }
        samples.sort_unstable();
        println!(
            "wrapper_lookup_loop wrappers={} median_us={:.3} min_us={:.3}",
            RUNTIME_WRAPPER_NAMES.len(),
            samples[ITERATIONS / 2] as f64 / 1000.0,
            samples[0] as f64 / 1000.0,
        );
    }

    #[test]
    #[ignore = "latency benchmark; run with --ignored --nocapture --test-threads=1"]
    fn latency_active_mode() {
        guest::exec::set_mode(None);
        let mut samples = Vec::with_capacity(ITERATIONS);
        for _ in 0..ITERATIONS {
            let started = Instant::now();
            black_box(guest::exec::active_mode());
            samples.push(started.elapsed().as_nanos());
        }
        samples.sort_unstable();
        println!(
            "active_mode median_us={:.3} min_us={:.3}",
            samples[ITERATIONS / 2] as f64 / 1000.0,
            samples[0] as f64 / 1000.0,
        );
    }
}

                                                                             
pub(crate) fn ensure_environment_stage(stage: u8) -> Result<bool, String> {
    if SKIP_ENVIRONMENT.load(AtomicOrdering::SeqCst) {
        return Ok(false);
    }
    let generation = guest::exec::session_generation();
    if generation == 0 {
        return Err("guest session is not attached".to_string());
    }
    if !environment_stage_pending(generation, stage)? {
        return Ok(false);
    }

    let started = std::time::Instant::now();
    let snapshot = guest::exec::ready_snapshot()?;
    let installation = (|| -> Result<(), String> {
        if stage == 1 {
        guest::env_native::prepare(snapshot.lua_state, snapshot.image_base)?;
        for (index, bytecode) in bootstrap_bytecode()?.iter().enumerate().take(2) {
            let returned = run_chunk(bytecode, &format!("synx_bootstrap_{index}"))?;
            logging::trace::info(&format!("bootstrap part {index} returned {returned:?}"));
        }
        }
        if stage == 2 {
        for (index, bytecode) in bootstrap_bytecode()?.iter().enumerate().skip(2) {
            let returned = run_chunk(bytecode, &format!("synx_bootstrap_{index}"))?;
            logging::trace::info(&format!("bootstrap part {index} returned {returned:?}"));
        }
        run_chunk(hardware_id_bytecode()?, "synx_hardware_id")?;
        }
        if stage == 3 {
        let prelude_result = run_chunk(prelude_bytecode()?, "synx_environment")?;
        logging::trace::info(&format!("extended environment returned {prelude_result:?}"));
        }
        if stage == 4 {
        let snapshot = guest::exec::ready_snapshot()?;
        guest::env_native::register(snapshot.lua_state, snapshot.image_base)?;
        native::fs::register()?;
        native::codec::register()?;
        native::bit::register()?;
        native::extensions::register()?;
        native::loadedmodules::register()?;
        native::run_on_thread::register()?;
        native::actor::register()?;
        run_chunk(runtime_wrapper_bytecode("actor.WRAPPER")?, "synx_actor_bridge")?;
        native::console::register()?;
        run_chunk(runtime_wrapper_bytecode("console.WRAPPER")?, "synx_console_wrappers")?;
        native::misc::register()?;
        run_chunk(runtime_wrapper_bytecode("misc.WRAPPER")?, "synx_misc_wrappers")?;
        run_chunk(runtime_wrapper_bytecode("os.WRAPPER")?, "synx_os_wrappers")?;
        native::fpscap::register()?;
        run_chunk(runtime_wrapper_bytecode("fpscap.WRAPPER")?, "synx_fpscap_wrappers")?;
        }
        if stage == 5 {
        native::newcclosure::register()?;
        native::metamethod_guard::register()?;
        native::fflag::register()?;
        native::fflag::apply_performance_defaults();
        run_chunk(runtime_wrapper_bytecode("fflag.WRAPPER")?, "synx_fflag_wrappers")?;
        native::network_owner::register()?;
        native::function_hash::register()?;
        run_chunk(runtime_wrapper_bytecode("function_hash.WRAPPER")?, "synx_function_hash_wrappers")?;
        native::asset::register()?;
        native::cache::register()?;
        native::callback::register()?;
        run_chunk(runtime_wrapper_bytecode("callback.WRAPPER")?, "synx_callback_wrapper")?;
        native::signal::register()?;
        native::signal_info::register()?;
        }
        if stage == 6 {
        native::click::register()?;
        run_chunk(runtime_wrapper_bytecode("click.WRAPPER")?, "synx_click_wrappers")?;
        native::interaction::register()?;
        run_chunk(runtime_wrapper_bytecode("interaction.WRAPPER")?, "synx_interaction_wrappers")?;
        native::replication::register()?;
        run_chunk(runtime_wrapper_bytecode("replication.WRAPPER")?, "synx_replication_wrapper")?;
        native::hui::register()?;
        native::reflection::register()?;
        native::hidden::register()?;
        run_chunk(runtime_wrapper_bytecode("hidden.WRAPPER")?, "synx_hidden_wrappers")?;
        }
        if stage == 7 {
        native::script_bytecode::register()?;
        run_chunk(runtime_wrapper_bytecode("script_bytecode.WRAPPER")?, "synx_script_bytecode_wrapper")?;
        native::teleport::register()?;
        run_chunk(runtime_wrapper_bytecode("teleport.WRAPPER")?, "synx_teleport_wrapper")?;
        run_chunk(runtime_wrapper_bytecode("fs.LISTFILES_WRAPPER")?, "synx_file_wrappers")?;
        run_chunk(runtime_wrapper_bytecode("fs.LOADSTRING_WRAPPER")?, "synx_loadstring_wrapper")?;
        logging::trace::info("filesystem native functions installed");
        native::crypto::register()?;
        run_chunk(runtime_wrapper_bytecode("crypto.WRAPPER")?, "synx_crypto_wrappers")?;
        logging::trace::info("cryptographic native functions installed");
        }
        if stage == 8 {
    native::http::register()?;
    run_chunk(runtime_wrapper_bytecode("http.WRAPPER")?, "synx_http_wrappers")?;
    logging::trace::info("HTTP native function installed");
    native::websocket::register()?;
    run_chunk(runtime_wrapper_bytecode("websocket.WRAPPER")?, "synx_websocket_wrappers")?;
    logging::trace::info("WebSocket native functions installed");
        }
        if stage == 9 {
    native::regex::register()?;
    run_chunk(runtime_wrapper_bytecode("regex.WRAPPER")?, "synx_regex_wrappers")?;
        }
        if stage == 10 {
    native::decompiler::register()?;
    run_chunk(post_http_bytecode()?, "synx_decompiler_wrappers")?;
    logging::trace::info("Synapse v2.7 decompiler installed");
        }
        if stage == 11 {
    native::closure::register()?;
    logging::trace::info("closure type functions installed");
    native::metatable::register()?;
    native::namecall::register()?;
    native::identity::register()?;
    run_chunk(runtime_wrapper_bytecode("identity.WRAPPER")?, "synx_identity_wrappers")?;
    native::hook::register()?;
    native::hook_layers::register()?;
    run_chunk(runtime_wrapper_bytecode("hook.WRAPPER")?, "synx_hook_wrappers")?;
    run_chunk(runtime_wrapper_bytecode("metamethod.WRAPPER")?, "synx_metamethod_wrappers")?;
    run_chunk(runtime_wrapper_bytecode("signal.WRAPPER")?, "synx_signal_wrappers")?;
        }
        if stage == 12 {
    run_chunk(httpget_guard_bytecode()?, "synx_httpget_namecall")?;
    native::origin::register()?;
    native::window::register()?;
    native::proto_hook::register()?;
    native::debug::register()?;
    native::gc::register()?;
    native::drawing::register()?;
    run_chunk(runtime_wrapper_bytecode("drawing.WRAPPER")?, "synx_drawing_wrapper")?;
        }
        if stage == 13 {
    renderer::drawing_library::preflight(generation)?;
        }
        if stage == 14 {
    renderer::drawing_library::install_after_preflight(generation)?;
        }
        if stage == 15 {
    run_chunk(runtime_wrapper_bytecode("debug.WRAPPER")?, "synx_debug_wrappers")?;
    run_chunk(runtime_wrapper_bytecode("proto_hook.WRAPPER")?, "synx_proto_hook_wrappers")?;
    run_chunk(runtime_wrapper_bytecode("extensions.WRAPPER")?, "synx_extension_wrappers")?;
    logging::trace::info("metatable functions installed");
    if let Err(reason) = native::deferred::install() {
        logging::trace::warn(&format!("executor signal callback scopes unavailable: {reason}"));
    }
    let finalize = environment_finalize_bytecode()?;
    run_chunk(&finalize, "synx_environment_finalize")?;
    crate::communication::error::clear();
    crate::communication::console_log::record(
        crate::communication::console_log::OutputLevel::Info,
        crate::communication::console_log::SESSION_RESET_TEXT,
    );
        }
        Ok(())
    })();
    if let Err(error) = installation {
        logging::trace::warn(&format!("environment stage {stage}/{ENVIRONMENT_STAGE_COUNT} failed after {} ms: {error}",
            started.elapsed().as_millis()));
        let _ = guest::env_native::restore(snapshot.lua_state);
        *ENV_PROGRESS.lock().unwrap_or_else(|p| p.into_inner()) = None;
        return Err(error);
    }
    if stage == ENVIRONMENT_STAGE_COUNT {
        *ENV_SESSION.lock().unwrap_or_else(|p| p.into_inner()) = Some(generation);
        *ENV_PROGRESS.lock().unwrap_or_else(|p| p.into_inner()) = None;
        logging::trace::info(&format!("environment installed for session generation {generation}; final stage {} ms",
            started.elapsed().as_millis()));
    } else {
        *ENV_PROGRESS.lock().unwrap_or_else(|p| p.into_inner()) = Some((generation, stage));
        logging::trace::info(&format!("environment stage {stage}/{ENVIRONMENT_STAGE_COUNT} completed for session generation {generation} in {} ms",
            started.elapsed().as_millis()));
    }
    Ok(true)
}

pub type CompileOptionsSize = scripts::luau::CompileOptions;

                                                                                    
pub fn compile_options_layout() -> (usize, usize, usize) {
    (
        core::mem::size_of::<scripts::luau::CompileOptions>(),
        core::mem::offset_of!(scripts::luau::CompileOptions, vector_precision),
        core::mem::offset_of!(scripts::luau::CompileOptions, mutable_globals),
    )
}

                                                                
pub fn compile_for_test(source: &str) -> Result<Vec<u8>, String> {
    scripts::luau::compile(source)
}

use core::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use elixir_win::k32;
use elixir_win::types::{Dword, Hmodule};

const DLL_PROCESS_ATTACH: Dword = 1;

pub static VERSION_TEXT: &[u8] = b"Synapse X 2.1.3b\0";

static BOOTSTRAPPED: AtomicBool = AtomicBool::new(false);
static MODULE: AtomicUsize = AtomicUsize::new(0);

                                                 
pub fn module() -> Hmodule {
    MODULE.load(Ordering::SeqCst) as Hmodule
}

                                                           
pub fn module_path() -> String {
    let handle = module();
    if handle.is_null() {
        return String::new();
    }
    let mut buffer = [0u16; 512];
    let length = unsafe { k32::GetModuleFileNameW(handle, buffer.as_mut_ptr(), buffer.len() as Dword) };
    if length == 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buffer[..length as usize])
}

                                                                                  
                                                                             
                                                       
pub fn pipe_tag() -> String {
    let path = module_path();
    if path.is_empty() {
        return "cpp".to_string();
    }
    let stem = std::path::Path::new(&path)
        .file_stem()
        .map(|value| value.to_string_lossy().into_owned())
        .unwrap_or_default();
    match stem.strip_prefix("synapse_x_executor") {
        Some(rest) => {
            let tag = rest.trim_start_matches('_');
            if tag.is_empty() { "cpp".to_string() } else { tag.to_string() }
        }
        None => "cpp".to_string(),
    }
}

                                                             
#[no_mangle]
pub extern "C" fn ExecutorVersion() -> *const u8 {
    VERSION_TEXT.as_ptr()
}

#[no_mangle]
pub extern "C" fn ExecutorRun() {
    bootstrap();
}

pub(crate) fn retire_actor_environment() -> bool {
    if !native::actor::has_prepared_environments() { return true; }
    let result = scheduler::submit(|| match native::actor::retire_active_session() {
        Ok(()) => (true, String::new()),
        Err(reason) => (false, reason),
    });
    match result {
        Ok((true, _)) => true,
        Ok((false, reason)) | Err(reason) => {
            logging::trace::warn(&format!("Actor environment retirement incomplete: {reason}"));
            false
        }
    }
}

#[no_mangle]
pub extern "C" fn ExecutorStop() {
    if BOOTSTRAPPED.swap(false, Ordering::SeqCst) {
        let _ = retire_actor_environment();
        communication::pipe::stop();
        native::http::stop();
        native::decompiler::stop();
        native::teleport::stop();
        native::drawing::stop();
        if let Err(reason) = native::proto_hook::restore_active_session() {
            logging::trace::warn(&format!("proto hook cleanup incomplete: {reason}"));
        }
        if let Err(reason) = native::deferred::uninstall() {
            logging::trace::warn(&format!("executor signal callback scopes remain mapped: {reason}"));
        }
        scheduler::uninstall();
        logging::trace::info("executor stopped");
    }
}

pub fn bootstrap() {
    if BOOTSTRAPPED.swap(true, Ordering::SeqCst) {
        return;
    }
    logging::trace::init("synapse_x_executor.dll (rust)");
    logging::trace::info(&format!("process id {}", k32::process_id()));
    if !communication::pipe::start() {
        logging::trace::error("control pipe did not start");
    }
    let _ = std::thread::Builder::new().name("synapse-env-prewarm".into())
        .stack_size(8 * 1024 * 1024)
        .spawn(|| {
            let started = std::time::Instant::now();
            match prewarm_environment_bytecode() {
                Ok(()) => logging::trace::info(&format!(
                    "background environment prewarm completed in {} ms",
                    started.elapsed().as_millis())),
                Err(reason) => logging::trace::warn(&format!(
                    "background environment prewarm failed: {reason}")),
            }
        });
}

unsafe extern "system" fn bootstrap_thread(_parameter: *mut c_void) -> Dword {
    bootstrap();
    0
}

                                                                             
                                                                        
#[no_mangle]
#[allow(clippy::not_unsafe_ptr_arg_deref)]
pub extern "system" fn DllMain(module: Hmodule, reason: Dword, _reserved: *mut c_void) -> i32 {    if reason == DLL_PROCESS_ATTACH {
        MODULE.store(module as usize, Ordering::SeqCst);
        unsafe {
            k32::DisableThreadLibraryCalls(module);
        }
        let thread = unsafe {
            k32::CreateThread(
                core::ptr::null_mut(),
                0,
                bootstrap_thread,
                core::ptr::null_mut(),
                0,
                core::ptr::null_mut(),
            )
        };
        if !thread.is_null() {
            unsafe {
                k32::CloseHandle(thread);
            }
        }
    }
    1
}

            
             
                 

           
                                                               
                                                                          
                                                                                    
                                                  
                                                                                                   
         
                                                                                
                                                                                   
                                                                                   
                                                                           
     

           
                                                       
                                                                                           
                                                                                      
                                                                                      
                                              
     

           
                                                     
                                                                                             
                                                              
                                                           
                                                                                           
                                                   
                                                          
                                                                                                   
                                                                    
                                                 
                                                            
                                                                                          
                                                                   
                                                                     
                                                           
                                                               
     

           
                                                        
                                                                                                   
                                                                                        
                                                              
                                                         
                                                                     
                                                           
                                                                                                   
     

           
                                                
                                                                                           
                     
                               
                      
                    
                           
                             
                         
                                  
                       
                       
                           
                      
           
                    
                                                                                         
                                               
              
         
     
 

            
                                    
           
                                                                  
                                                               
                                                     
                                                           
                                                                  
                                                                                               
     

           
                                          
                                                   
                                                          
                                                                               
         
     
 
