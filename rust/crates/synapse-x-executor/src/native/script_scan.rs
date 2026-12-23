//! Script-enumeration and instance-cache family.
//!
//! This is the native home of the shared chain that used to live in the Lua
//! prelude: GC snapshots, the scan budget, environment/script/thread
//! resolution, `filtergc`/`getscripts`/`getinstances`, and the instance cache
//! behind `cloneref`. Long scans are resumable jobs; the native continuation
//! re-enters them after a cooperative yield.

use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use guest::layout::{TAG_FUNCTION, TAG_NUMBER, TAG_TABLE, TAG_THREAD};
use guest::memory::{plausible_ptr, read_ptr, read_u8, read_u32};

use crate::native::gc;
use crate::native::scan::{self, Budget, Cell, Outcome};
use crate::native::support;

const SCRIPT_SCAN_YIELD_SECONDS: f64 = 0.002;
const MODULE_SCAN_BATCH: usize = 32;
const MAX_SCRIPT_THREAD_DEPTH: usize = 256;
const CACHE_SCAN_REGISTRY_LIMIT: usize = 512;
const CACHE_SCAN_ENTRY_LIMIT: usize = 65536;
const MAX_RESULTS: usize = i32::MAX as usize - 1;
const UDATA_INSTANCE: usize = 0x10;
const UDATA_LENGTH: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Progress { Wait, Done }

// ---------------------------------------------------------------------------
// Instance and property helpers
// ---------------------------------------------------------------------------

fn instance_pointer(cell: &Cell) -> Option<usize> {
    if scan::cell_tag(cell) != scan::TAG_USERDATA { return None; }
    let userdata = scan::cell_address(cell);
    if !plausible_ptr(userdata) || read_u8(userdata + 1)? != scan::TAG_USERDATA as u8
        || read_u32(userdata + UDATA_LENGTH)? < 16 { return None; }
    let instance = read_ptr(userdata + UDATA_INSTANCE).filter(|&p| plausible_ptr(p))?;
    if !guest::Guest::new().is_instance(instance) { return None; }
    Some(instance)
}

fn is_instance(cell: &Cell) -> bool { instance_pointer(cell).is_some() }

fn instance_equal(left: &Cell, right: &Cell) -> bool {
    match (instance_pointer(left), instance_pointer(right)) {
        (Some(a), Some(b)) => a == b,
        _ => scan::raw_equal(left, right),
    }
}

fn class_name(lua_state: usize, instance: &Cell) -> Result<Option<String>, usize> {
    Ok(support::index_object(lua_state, instance, "ClassName")?
        .and_then(|value| scan::string_text(&value)))
}

fn is_a(lua_state: usize, instance: &Cell, class: &str) -> Result<bool, usize> {
    let argument = support::push_text(lua_state, class).ok_or(0usize)?;
    let count = support::call_object(lua_state, instance, "IsA", &[argument])?;
    Ok(count >= 1 && support::result_cell(lua_state, 0).is_some_and(|cell| scan::truthy(&cell)))
}

fn call_method(lua_state: usize, object: &Cell, name: &str, extra: &[Cell])
    -> Result<usize, usize> {
    support::call_object(lua_state, object, name, extra)
}

fn get_service(lua_state: usize, game: &Cell, name: &str) -> Result<Option<Cell>, usize> {
    let argument = support::push_text(lua_state, name).ok_or(0usize)?;
    let count = support::call_object(lua_state, game, "GetService", &[argument])?;
    Ok((count >= 1).then(|| support::result_cell(lua_state, 0)).flatten())
}

fn is_descendant_of(lua_state: usize, child: &Cell, ancestor: &Cell)
    -> Result<bool, usize> {
    let count = support::call_object(lua_state, child, "IsDescendantOf", &[*ancestor])?;
    Ok(count >= 1 && support::result_cell(lua_state, 0).is_some_and(|cell| scan::truthy(&cell)))
}

fn lua_typeof(lua_state: usize, cell: &Cell) -> Result<String, usize> {
    let function = support::global_function(lua_state, "typeof").ok_or(0usize)?;
    let count = support::call_lua(lua_state, function, &[*cell])?;
    if count < 1 { return Ok(String::new()); }
    Ok(support::result_cell(lua_state, 0)
        .and_then(|value| scan::string_text(&value)).unwrap_or_default())
}

fn os_clock(lua_state: usize) -> Option<f64> {
    let library = support::global_table(lua_state, "os")?;
    let clock = support::table_field_function(library, "clock")?;
    let count = support::call_lua(lua_state, clock, &[]).ok()?;
    if count < 1 { return None; }
    support::result_cell(lua_state, 0).and_then(|cell| scan::number_of(&cell))
}

fn can_yield_script_scan(lua_state: usize) -> bool {
    // The continuation makes yielding legal inside a native even though
    // coroutine.isyieldable() only counts C calls; a refused wait is caught.
    let Some(task) = support::global_table(lua_state, "task") else { return false; };
    support::table_field_function(task, "wait").is_some()
}

fn task_wait(lua_state: usize) -> Result<(), usize> {
    let wait = support::global_table(lua_state, "task")
        .and_then(|task| support::table_field_function(task, "wait")).ok_or(0usize)?;
    support::call_lua(lua_state, wait, &[]).map(|_| ())
}

// ---------------------------------------------------------------------------
// Instance scan: game descendants, GC instances and detached roots
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
enum InstanceMode { All, Nil }

#[derive(Clone, Copy, PartialEq, Eq)]
enum InstancePhase { Start, Descendants, GcSnapshot, Gc, Detached, Done }

struct InstanceScan {
    mode: InstanceMode,
    phase: InstancePhase,
    game: Option<Cell>,
    seen: HashSet<usize>,
    inspected: HashSet<usize>,
    detached: Vec<Cell>,
    descendants: Vec<Cell>,
    descendants_index: usize,
    snapshot: Option<Cell>,
    snapshot_values: Vec<Cell>,
    snapshot_index: usize,
    detached_index: usize,
    detached_list: Vec<Cell>,
    detached_list_index: usize,
    results: Vec<Cell>,
    /// Held for its Drop: releases the keepalive roots when the job ends.
    #[allow(dead_code)]
    roots: scan::Roots,
    budget: Budget,
}

impl InstanceScan {
    fn new(lua_state: usize, mode: InstanceMode) -> Self {
        Self {
            mode, phase: InstancePhase::Start, game: None,
            seen: HashSet::new(), inspected: HashSet::new(), detached: Vec::new(),
            descendants: Vec::new(), descendants_index: 0,
            snapshot: None, snapshot_values: Vec::new(), snapshot_index: 0,
            detached_index: 0, detached_list: Vec::new(), detached_list_index: 0,
            results: Vec::new(), roots: scan::Roots::new(lua_state),
            budget: Budget::fixed(lua_state, 64, Duration::from_secs_f64(SCRIPT_SCAN_YIELD_SECONDS)),
        }
    }

    fn add(&mut self, instance: &Cell) {
        if !is_instance(instance) { return; }
        if self.seen.insert(scan::cell_address(instance)) { self.results.push(*instance); }
    }

    fn step(&mut self, lua_state: usize) -> Result<Progress, usize> {
        loop {
            match self.phase {
                InstancePhase::Start => {
                    let game = support::global_value(lua_state, "game").ok_or(0usize)?;
                    self.game = Some(game);
                    if self.mode == InstanceMode::All {
                        self.add(&game);
                        let count = call_method(lua_state, &game, "GetDescendants", &[])?;
                        if count >= 1 {
                            if let Some(table) = support::result_cell(lua_state, 0)
                                .filter(|cell| scan::cell_tag(cell) == TAG_TABLE) {
                                self.descendants = scan::array_items(scan::cell_address(&table));
                            }
                        }
                        self.phase = InstancePhase::Descendants;
                    } else {
                        self.phase = InstancePhase::GcSnapshot;
                    }
                }
                InstancePhase::Descendants => {
                    if self.descendants_index >= self.descendants.len() {
                        self.phase = if self.mode == InstanceMode::All {
                            InstancePhase::GcSnapshot
                        } else { InstancePhase::Done };
                        continue;
                    }
                    let instance = self.descendants[self.descendants_index];
                    self.descendants_index += 1;
                    let key = scan::cell_address(&instance);
                    if self.seen.insert(key) { self.results.push(instance); }
                    if self.budget.tick() { return Ok(Progress::Wait); }
                }
                InstancePhase::GcSnapshot => {
                    let objects = gc::snapshot_objects(lua_state, false)
                        .map_err(|_| 0usize)?;
                    let values: Vec<Cell> = objects.into_iter()
                        .filter(|(_, tag)| *tag as u32 == scan::TAG_USERDATA)
                        .map(|(object, tag)| support::cell_from(object, tag as u32))
                        .collect();
                    let Some(table) = scan::build_sequence(lua_state, &values) else {
                        return Err(0);
                    };
                    if self.roots.root(&table).is_none() { return Err(0); }
                    self.snapshot = Some(table);
                    self.snapshot_values = values;
                    self.snapshot_index = 0;
                    self.phase = InstancePhase::Gc;
                }
                InstancePhase::Gc => {
                    if self.snapshot_index >= self.snapshot_values.len() {
                        self.phase = if self.mode == InstanceMode::All {
                            InstancePhase::Detached
                        } else { InstancePhase::Done };
                        continue;
                    }
                    let value = self.snapshot_values[self.snapshot_index];
                    self.snapshot_index += 1;
                    if is_instance(&value) && self.inspected.insert(scan::cell_address(&value)) {
                        match self.mode {
                            InstanceMode::All => {
                                self.add(&value);
                                let game = self.game;
                                if !game.is_some_and(|game| instance_equal(&value, &game)) {
                                    match support::index_object(lua_state, &value, "Parent") {
                                        Ok(Some(parent)) if !scan::is_nil(&parent) => {}
                                        Ok(_) => self.detached.push(value),
                                        Err(_) => {}
                                    }
                                }
                            }
                            InstanceMode::Nil => {
                                match support::index_object(lua_state, &value, "Parent") {
                                    Ok(Some(parent)) if !scan::is_nil(&parent) => {}
                                    Ok(_) => {
                                        if self.seen.insert(scan::cell_address(&value)) {
                                            self.results.push(value);
                                        }
                                    }
                                    Err(_) => {}
                                }
                            }
                        }
                    }
                    if self.budget.tick() { return Ok(Progress::Wait); }
                }
                InstancePhase::Detached => {
                    if self.detached_list_index >= self.detached_list.len() {
                        if self.detached_index >= self.detached.len() {
                            self.phase = InstancePhase::Done;
                            continue;
                        }
                        let root = self.detached[self.detached_index];
                        self.detached_index += 1;
                        self.detached_list.clear();
                        self.detached_list_index = 0;
                        match call_method(lua_state, &root, "GetDescendants", &[]) {
                            Ok(count) if count >= 1 => {
                                if let Some(table) = support::result_cell(lua_state, 0)
                                    .filter(|cell| scan::cell_tag(cell) == TAG_TABLE) {
                                    self.detached_list =
                                        scan::array_items(scan::cell_address(&table));
                                }
                            }
                            Ok(_) | Err(_) => {}
                        }
                        continue;
                    }
                    let child = self.detached_list[self.detached_list_index];
                    self.detached_list_index += 1;
                    self.add(&child);
                    if self.budget.tick() { return Ok(Progress::Wait); }
                }
                InstancePhase::Done => return Ok(Progress::Done),
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Thread visiting
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
enum Poll { Candidate(Cell), Wait, Done }

/// The visited-thread set. A thread object is visited once even when it is
/// reachable from both the registry and the GC snapshot.
#[derive(Default)]
struct ThreadCandidates { seen: HashSet<usize> }

impl ThreadCandidates {
    fn accept(&mut self, address: usize) -> bool { self.seen.insert(address) }

    
#[cfg(test)]
    fn collect(&mut self, values: impl IntoIterator<Item = usize>) -> Vec<usize> {
        values.into_iter().filter(|value| self.accept(*value)).collect()
    }
}

struct ThreadWalker {
    phase: u8,
    registry: Option<Cell>,
    registry_started: bool,
    registry_cursor: scan::TableCursor,
    pending: Vec<Cell>,
    seen: ThreadCandidates,
    snapshot: Option<Cell>,
    snapshot_values: Vec<Cell>,
    snapshot_index: usize,
    roots: scan::Roots,
    budget: Budget,
}

impl ThreadWalker {
    fn new(lua_state: usize) -> Self {
        Self {
            phase: 0, registry: None, registry_started: false,
            registry_cursor: scan::TableCursor::new(), pending: Vec::new(), seen: ThreadCandidates::default(), snapshot: None,
            snapshot_values: Vec::new(), snapshot_index: 0, roots: scan::Roots::new(lua_state),
            budget: Budget::fixed(lua_state, 64, Duration::from_secs_f64(SCRIPT_SCAN_YIELD_SECONDS)),
        }
    }

    fn status(lua_state: usize, thread: &Cell) -> Result<String, usize> {
        let library = support::global_table(lua_state, "coroutine").ok_or(0usize)?;
        let status = support::table_field_function(library, "status").ok_or(0usize)?;
        let count = support::call_lua(lua_state, status, &[*thread])?;
        if count < 1 { return Ok(String::new()); }
        Ok(support::result_cell(lua_state, 0)
            .and_then(|cell| scan::string_text(&cell)).unwrap_or_default())
    }

    fn inspect(&mut self, lua_state: usize, value: &Cell) -> Result<Option<Cell>, usize> {
        if scan::cell_tag(value) != TAG_THREAD { return Ok(None); }
        if !self.seen.accept(scan::cell_address(value)) { return Ok(None); }
        if Self::status(lua_state, value)? == "dead" { return Ok(None); }
        Ok(Some(*value))
    }

    fn poll(&mut self, lua_state: usize) -> Result<Poll, usize> {
        loop {
            if let Some(value) = self.pending.pop() {
                if let Some(thread) = self.inspect(lua_state, &value)? {
                    return Ok(Poll::Candidate(thread));
                }
                continue;
            }
            match self.phase {
                0 => {
                    if !self.registry_started {
                        self.registry_started = true;
                        self.registry = Some(call_method_registry(lua_state)?);
                    }
                    let Some(registry) = self.registry else { self.phase = 1; continue; };
                    match self.registry_cursor.next(scan::cell_address(&registry)) {
                        Ok(Some((key, value))) => {
                            self.pending.push(value);
                            self.pending.push(key);
                            if self.budget.tick() { return Ok(Poll::Wait); }
                        }
                        Ok(None) => self.phase = 1,
                        Err(()) => self.phase = 1,
                    }
                }
                1 => {
                    if self.snapshot.is_none() {
                        let objects = gc::snapshot_objects(lua_state, false).map_err(|_| 0usize)?;
                        let values: Vec<Cell> = objects.into_iter()
                            .filter(|(_, tag)| *tag as u32 == TAG_THREAD)
                            .map(|(object, tag)| support::cell_from(object, tag as u32))
                            .collect();
                        let Some(table) = scan::build_sequence(lua_state, &values) else {
                            return Ok(Poll::Done);
                        };
                        if self.roots.root(&table).is_none() { return Ok(Poll::Done); }
                        self.snapshot = Some(table);
                        self.snapshot_values = values;
                        self.snapshot_index = 0;
                    }
                    if self.snapshot_index >= self.snapshot_values.len() {
                        return Ok(Poll::Done);
                    }
                    let value = self.snapshot_values[self.snapshot_index];
                    self.snapshot_index += 1;
                    if let Some(thread) = self.inspect(lua_state, &value)? {
                        return Ok(Poll::Candidate(thread));
                    }
                    if self.budget.tick() { return Ok(Poll::Wait); }
                }
                _ => return Ok(Poll::Done),
            }
        }
    }
}

fn call_method_registry(lua_state: usize) -> Result<Cell, usize> {
    let count = scan::call_global(lua_state, "getreg", &[])?;
    if count < 1 { return Err(0); }
    support::result_cell(lua_state, 0).ok_or(0)
}

// ---------------------------------------------------------------------------
// Script environment resolution
// ---------------------------------------------------------------------------

fn script_from_environment(lua_state: usize, environment: &Cell) -> Result<Option<Cell>, usize> {
    if scan::type_name(environment) != "table" { return Ok(None); }
    let script = support::index_object(lua_state, environment, "script").unwrap_or_default();
    let Some(script) = script else { return Ok(None); };
    if lua_typeof(lua_state, &script)? != "Instance" { return Ok(None); }
    let class = class_name(lua_state, &script)?;
    if matches!(class.as_deref(), Some("LocalScript" | "ModuleScript" | "Script")) {
        Ok(Some(script))
    } else {
        Ok(None)
    }
}

fn script_owner_from_provider(lua_state: usize, thread: &Cell) -> Result<Option<Cell>, usize> {
    let provider = support::global_function(lua_state, "__synx_getscriptfromthread_raw");
    let Some(provider) = provider else { return Ok(None); };
    if scan::cell_tag(thread) != TAG_THREAD { return Ok(None); }
    let Some(results) = scan::pcall_function(lua_state, provider, &[*thread]) else {
        return Ok(None);
    };
    let ok = results.first().is_some_and(scan::truthy);
    let script = results.get(1).copied();
    let reason = results.get(2).copied();
    if !ok || reason.is_some_and(|reason| !scan::is_nil(&reason)) { return Ok(None); }
    let Some(script) = script else { return Ok(None); };
    if lua_typeof(lua_state, &script)? != "Instance" { return Ok(None); }
    let class = class_name(lua_state, &script)?;
    if matches!(class.as_deref(),
        Some("LocalScript" | "ModuleScript" | "Script" | "CoreScript")) {
        Ok(Some(script))
    } else {
        Ok(None)
    }
}

fn pcall_function_value(lua_state: usize, function: usize, arguments: &[Cell])
    -> Option<Vec<Cell>> {
    scan::pcall_function(lua_state, function, arguments)
}

/// Resolves the script owner and environment for a thread by walking its call
/// stack. The owner/environment pair is the "current script environment" the
/// family shares.
fn thread_script_environment(lua_state: usize, thread: &Cell)
    -> Result<(Option<Cell>, Option<Cell>), usize> {
    if scan::cell_tag(thread) != TAG_THREAD { return Ok((None, None)); }
    let Some(debug_info) = support::global_table(lua_state, "debug")
        .and_then(|debug| support::table_field_function(debug, "info")) else {
        return Ok((None, None));
    };
    let Some(getfenv) = support::global_function(lua_state, "getfenv") else {
        return Ok((None, None));
    };
    let owner_start = script_owner_from_provider(lua_state, thread)?;
    let mut owner = owner_start;
    let mut owner_environment = None;
    let mut fallback_environment = None;
    let executor_environment = match support::call_lua(lua_state, getfenv, &[]) {
        Ok(count) if count >= 1 => support::result_cell(lua_state, 0),
        Ok(_) => None,
        Err(_) => None,
    };
    let genv = support::executor_globals().map(support::table_cell);
    let mut thread_environment = None;
    if let Some(provider) = support::global_function(lua_state, "__synx_gettenv_raw") {
        if let Some(results) = pcall_function_value(lua_state, provider, &[*thread]) {
            if results.first().is_some_and(scan::truthy) {
                if let Some(value) = results.get(1).filter(|cell| scan::type_name(cell) == "table") {
                    thread_environment = Some(*value);
                }
            }
        }
    }
    let mut level = 0usize;
    while level < MAX_SCRIPT_THREAD_DEPTH {
        let Some(results) = pcall_function_value(lua_state, debug_info,
            &[*thread, support::number_cell(level as f64),
                text_cell(lua_state, "f").unwrap_or_else(support::nil_cell)]) else {
            break;
        };
        let ok = results.first().is_some_and(scan::truthy);
        let closure = results.get(1).copied();
        if !ok || closure.is_none() { break; }
        let closure = closure.unwrap();
        if scan::cell_tag(&closure) == TAG_FUNCTION {
            if let Some(environment_results) = pcall_function_value(lua_state, getfenv,
                &[closure]) {
                let env_ok = environment_results.first().is_some_and(scan::truthy);
                let environment = environment_results.get(1).copied();
                if env_ok {
                    if let Some(environment) = environment
                        .filter(|cell| scan::type_name(cell) == "table") {
                        if let Some(script) = script_from_environment(lua_state, &environment)? {
                            match owner {
                                None => { owner = Some(script); owner_environment = Some(environment); }
                                Some(current) if instance_equal(&script, &current) => {
                                    owner_environment = Some(environment);
                                }
                                Some(_) => {}
                            }
                        }
                        if owner.is_some() && fallback_environment.is_none()
                            && !genv.is_some_and(|genv| scan::raw_equal(&environment, &genv))
                            && !executor_environment.is_some_and(|executor| {
                                scan::raw_equal(&environment, &executor)
                            }) {
                            fallback_environment = Some(environment);
                        }
                    }
                }
            }
        }
        level += 1;
    }
    if owner_environment.is_none() { owner_environment = fallback_environment; }
    if owner.is_some() {
        if let Some(thread_environment) = thread_environment
            .filter(|cell| scan::type_name(cell) == "table") {
            let excluded = genv.is_some_and(|genv| scan::raw_equal(&thread_environment, &genv))
                || executor_environment.is_some_and(|executor| {
                    scan::raw_equal(&thread_environment, &executor)
                });
            if !excluded {
                let renv = support::global_function(lua_state, "getrenv")
                    .and_then(|function| pcall_function_value(lua_state, function, &[]))
                    .and_then(|results| {
                        let ok = results.first().is_some_and(scan::truthy);
                        ok.then(|| results.get(1).copied()).flatten()
                    });
                let matches_renv = renv.is_some_and(|renv| {
                    scan::raw_equal(&thread_environment, &renv)
                });
                if !matches_renv {
                    let thread_has_script = script_from_environment(lua_state,
                        &thread_environment)?.is_some();
                    if owner_environment.is_none() || !thread_has_script {
                        owner_environment = Some(thread_environment);
                    }
                }
            }
        }
    }
    Ok((owner, owner_environment))
}

// ---------------------------------------------------------------------------
// Thread jobs: getrunningscripts, getscriptthread, getsenv
// ---------------------------------------------------------------------------

enum ThreadMode {
    RunningScripts { include_core: bool, core_gui: Option<Cell>, core_packages: Option<Cell>,
        seen: HashSet<usize>, scripts: Vec<Cell> },
    ScriptThread { script: Cell },
    ScriptEnv { script: Cell },
}

struct ThreadJob {
    walker: ThreadWalker,
    mode: ThreadMode,
    result: Option<Cell>,
    /// Held for its Drop: releases the keepalive roots when the job ends.
    #[allow(dead_code)]
    roots: scan::Roots,
}

impl ThreadJob {
    fn advance(&mut self, lua_state: usize) -> Outcome {
        loop {
            match self.walker.poll(lua_state) {
                Ok(Poll::Wait) => return Outcome::Wait,
                Ok(Poll::Done) => return self.finish(lua_state),
                Ok(Poll::Candidate(thread)) => {
                    match self.visit(lua_state, &thread) {
                        Ok(true) => return self.finish(lua_state),
                        Ok(false) => {}
                        Err(address) => return Outcome::Error(scan::finish(address)),
                    }
                }
                Err(address) => return Outcome::Error(scan::finish(address)),
            }
        }
    }

    fn visit(&mut self, lua_state: usize, thread: &Cell) -> Result<bool, usize> {
        match &mut self.mode {
            ThreadMode::RunningScripts { include_core, core_gui, core_packages, seen, scripts } => {
                let (owner, _environment) = thread_script_environment(lua_state, thread)?;
                let Some(owner) = owner else { return Ok(false); };
                if seen.contains(&scan::cell_address(&owner)) { return Ok(false); }
                let core = match core_gui {
                    Some(core) => is_descendant_of(lua_state, &owner, core)?,
                    None => false,
                } || match core_packages {
                    Some(core) => is_descendant_of(lua_state, &owner, core)?,
                    None => false,
                };
                if core && !*include_core { return Ok(false); }
                seen.insert(scan::cell_address(&owner));
                scripts.push(owner);
                Ok(false)
            }
            ThreadMode::ScriptThread { script } => {
                let Some(provider) =
                    support::global_function(lua_state, "__synx_getscriptfromthread_raw")
                else { return Err(0); };
                let Some(results) = scan::pcall_function(lua_state, provider, &[*thread])
                    else { return Ok(false); };
                let ok = results.first().is_some_and(scan::truthy);
                let owner = results.get(1).copied();
                let reason = results.get(2).copied();
                if ok && !reason.is_some_and(|reason| !scan::is_nil(&reason))
                    && owner.is_some_and(|owner| instance_equal(&owner, script)) {
                    self.result = Some(*thread);
                    return Ok(true);
                }
                Ok(false)
            }
            ThreadMode::ScriptEnv { script } => {
                let (owner, environment) = thread_script_environment(lua_state, thread)?;
                if owner.is_some_and(|owner| instance_equal(&owner, script)) {
                    if let Some(environment) = environment
                        .filter(|cell| scan::type_name(cell) == "table") {
                        self.result = Some(environment);
                        return Ok(true);
                    }
                }
                Ok(false)
            }
        }
    }

    fn finish(&mut self, lua_state: usize) -> Outcome {
        match &self.mode {
            ThreadMode::RunningScripts { scripts, .. } => {
                match scan::build_sequence(lua_state, scripts) {
                    Some(table) => done_cell(lua_state, &table),
                    None => Outcome::Done(0),
                }
            }
            ThreadMode::ScriptThread { .. } | ThreadMode::ScriptEnv { .. } => match self.result {
                Some(result) => done_cell(lua_state, &result),
                None => {
                    if support::push_nil(lua_state) == 1 { Outcome::Done(1) } else { Outcome::Done(0) }
                }
            },
        }
    }
}

fn done_cell(lua_state: usize, cell: &Cell) -> Outcome {
    if support::push_cell(lua_state, cell) { Outcome::Done(1) } else { Outcome::Done(0) }
}

// ---------------------------------------------------------------------------
// getscripts / getmodules
// ---------------------------------------------------------------------------

struct ScriptsJob {
    phase: u8,
    include_core: bool,
    scan: InstanceScan,
    core_gui: Option<Cell>,
    core_packages: Option<Cell>,
    client_context: Option<Cell>,
    scripts: Vec<Cell>,
    index: usize,
    budget: Budget,
}

impl ScriptsJob {
    fn advance(&mut self, lua_state: usize) -> Outcome {
        loop {
            match self.phase {
                0 => match self.scan.step(lua_state) {
                    Ok(Progress::Wait) => return Outcome::Wait,
                    Ok(Progress::Done) => {
                        match self.setup(lua_state) {
                            Ok(()) => self.phase = 1,
                            Err(address) => return Outcome::Error(scan::finish(address)),
                        }
                    }
                    Err(address) => return Outcome::Error(scan::finish(address)),
                },
                1 => {
                    if self.index >= self.scan.results.len() { return self.finish(lua_state); }
                    let instance = self.scan.results[self.index];
                    self.index += 1;
                    match self.select(lua_state, &instance) {
                        Ok(()) => {}
                        Err(address) => return Outcome::Error(scan::finish(address)),
                    }
                    if self.budget.tick() { return Outcome::Wait; }
                }
                _ => return self.finish(lua_state),
            }
        }
    }

    fn setup(&mut self, lua_state: usize) -> Result<(), usize> {
        self.budget = Budget::new(lua_state, Some(self.scan.results.len()));
        let game = support::global_value(lua_state, "game").ok_or(0usize)?;
        if !self.include_core {
            self.core_gui = get_service(lua_state, &game, "CoreGui")?;
            self.core_packages = get_service(lua_state, &game, "CorePackages")?;
        }
        let enumeration = support::global_table(lua_state, "Enum").ok_or(0usize)?;
        let run_context = support::lookup_string_field(enumeration, "RunContext")
            .filter(|(_, tag)| tag & support::TAG_MASK == TAG_TABLE)
            .map(|(value, _)| value).ok_or(0usize)?;
        self.client_context = support::lookup_string_field(run_context, "Client")
            .map(|(value, tag)| support::cell_from(value, tag));
        Ok(())
    }

    fn select(&mut self, lua_state: usize, instance: &Cell) -> Result<(), usize> {
        let class = class_name(lua_state, instance)?;
        let Some(class) = class else { return Ok(()); };
        if !matches!(class.as_str(), "LocalScript" | "ModuleScript" | "Script") {
            return Ok(());
        }
        if let Some(core) = self.core_gui {
            if is_descendant_of(lua_state, instance, &core)? { return Ok(()); }
        }
        if let Some(core) = self.core_packages {
            if is_descendant_of(lua_state, instance, &core)? { return Ok(()); }
        }
        if class == "Script" {
            if let Ok(Some(context)) = support::index_object(lua_state, instance, "RunContext") {
                if self.client_context.is_some_and(|client| scan::raw_equal(&context, &client)) {
                    self.scripts.push(*instance);
                }
            }
        } else {
            self.scripts.push(*instance);
        }
        Ok(())
    }

    fn finish(&mut self, lua_state: usize) -> Outcome {
        match scan::build_sequence(lua_state, &self.scripts) {
            Some(table) => done_cell(lua_state, &table),
            None => Outcome::Done(0),
        }
    }
}

struct ModulesJob {
    phase: u8,
    descendants: Vec<Cell>,
    index: usize,
    modules: Vec<Cell>,
    core_gui: Option<Cell>,
    core_packages: Option<Cell>,
    include_core: bool,
    budget: Budget,
}

impl ModulesJob {
    fn advance(&mut self, lua_state: usize) -> Outcome {
        loop {
            match self.phase {
                0 => {
                    let game = match support::global_value(lua_state, "game") {
                        Some(game) => game,
                        None => return Outcome::Error(scan::error_result(lua_state,
                            "game is unavailable")),
                    };
                    self.core_gui = if self.include_core { None } else {
                        match get_service(lua_state, &game, "CoreGui") {
                            Ok(value) => value,
                            Err(address) => return Outcome::Error(scan::finish(address)),
                        }
                    };
                    self.core_packages = if self.include_core { None } else {
                        match get_service(lua_state, &game, "CorePackages") {
                            Ok(value) => value,
                            Err(address) => return Outcome::Error(scan::finish(address)),
                        }
                    };
                    match call_method(lua_state, &game, "GetDescendants", &[]) {
                        Ok(count) if count >= 1 => {
                            if let Some(table) = support::result_cell(lua_state, 0)
                                .filter(|cell| scan::cell_tag(cell) == TAG_TABLE) {
                                self.descendants =
                                    scan::array_items(scan::cell_address(&table));
                            }
                        }
                        Ok(_) => {}
                        Err(address) => return Outcome::Error(scan::finish(address)),
                    }
                    self.budget = Budget::new(lua_state, Some(self.descendants.len()));
                    self.phase = 1;
                }
                1 => {
                    if self.index >= self.descendants.len() { return self.finish(lua_state); }
                    let instance = self.descendants[self.index];
                    self.index += 1;
                    match class_name(lua_state, &instance) {
                        Ok(Some(class)) if class == "ModuleScript" => {
                            match self.excluded(lua_state, &instance) {
                                Ok(true) => {}
                                Ok(false) => self.modules.push(instance),
                                Err(address) => return Outcome::Error(scan::finish(address)),
                            }
                        }
                        Ok(_) => {}
                        Err(address) => return Outcome::Error(scan::finish(address)),
                    }
                    if self.budget.tick() { return Outcome::Wait; }
                }
                _ => return self.finish(lua_state),
            }
        }
    }

    fn excluded(&self, lua_state: usize, instance: &Cell) -> Result<bool, usize> {
        if self.include_core { return Ok(false); }
        if let Some(core) = self.core_gui {
            if is_descendant_of(lua_state, instance, &core)? { return Ok(true); }
        }
        if let Some(core) = self.core_packages {
            if is_descendant_of(lua_state, instance, &core)? { return Ok(true); }
        }
        Ok(false)
    }

    fn finish(&mut self, lua_state: usize) -> Outcome {
        let Some(table) = scan::build_sequence(lua_state, &self.modules) else {
            return Outcome::Done(0);
        };
        // for module in getmodules() yields periodically; the __iter metamethod
        // is a native closure with its own continuation.
        let Some(metatable) = support::create_table(lua_state, 0, 1) else {
            return done_cell(lua_state, &table);
        };
        let metatable_cell = support::table_cell(metatable);
        let Some(iterator) = modules_iter_meta(lua_state) else {
            return done_cell(lua_state, &table);
        };
        if !support::set_field_value(lua_state, metatable, "__iter", &iterator) {
            return done_cell(lua_state, &table);
        }
        if !support::set_metatable(lua_state, &table, &metatable_cell) {
            return done_cell(lua_state, &table);
        }
        done_cell(lua_state, &table)
    }
}

// ---------------------------------------------------------------------------
// getloadedmodules
// ---------------------------------------------------------------------------

struct LoadedModulesJob {
    phase: u8,
    scan: Option<InstanceScan>,
    instances: Vec<Cell>,
    index: usize,
    candidates: Vec<Cell>,
    modules: Option<Cell>,
    modules_root: Option<scan::Roots>,
    candidates_table: Option<Cell>,
    candidates_root: Option<scan::Roots>,
    core_gui: Option<Cell>,
    core_packages: Option<Cell>,
    any_context: bool,
    bulk: usize,
    first: usize,
    count: usize,
    length: usize,
    budget: Budget,
}

impl LoadedModulesJob {
    fn advance(&mut self, lua_state: usize) -> Outcome {
        loop {
            match self.phase {
                0 => {
                    let Some(bulk) = support::global_function(lua_state,
                        "__synx_getloadedmodules_bulk_raw") else {
                        return Outcome::Error(scan::error_result(lua_state,
                            "loaded-module cache backend is unavailable"));
                    };
                    self.bulk = bulk;
                    self.scan = Some(InstanceScan::new(lua_state, InstanceMode::All));
                    self.phase = 1;
                }
                1 => {
                    let Some(scan) = self.scan.as_mut() else { self.phase = 2; continue; };
                    match scan.step(lua_state) {
                        Ok(Progress::Wait) => return Outcome::Wait,
                        Ok(Progress::Done) => {
                            self.instances = scan.results.clone();
                            self.phase = 2;
                        }
                        Err(_) => {
                            self.instances.clear();
                            let game = match support::global_value(lua_state, "game") {
                                Some(game) => game,
                                None => return Outcome::Error(scan::finish(0)),
                            };
                            match call_method(lua_state, &game, "GetDescendants", &[]) {
                                Ok(count) if count >= 1 => {
                                    if let Some(table) = support::result_cell(lua_state, 0)
                                        .filter(|cell| scan::cell_tag(cell) == TAG_TABLE) {
                                        self.instances = scan::array_items(
                                            scan::cell_address(&table));
                                    }
                                }
                                Ok(_) => {}
                                Err(address) => return Outcome::Error(scan::finish(address)),
                            }
                            self.phase = 2;
                        }
                    }
                }
                2 => {
                    let game = match support::global_value(lua_state, "game") {
                        Some(game) => game,
                        None => return Outcome::Error(scan::finish(0)),
                    };
                    if !self.any_context {
                        self.core_gui = match get_service(lua_state, &game, "CoreGui") {
                            Ok(value) => value,
                            Err(address) => return Outcome::Error(scan::finish(address)),
                        };
                        self.core_packages = match get_service(lua_state, &game, "CorePackages") {
                            Ok(value) => value,
                            Err(address) => return Outcome::Error(scan::finish(address)),
                        };
                    }
                    self.phase = 3;
                }
                3 => {
                    if self.index >= self.instances.len() { self.phase = 4; continue; }
                    let instance = self.instances[self.index];
                    self.index += 1;
                    match class_name(lua_state, &instance) {
                        Ok(Some(class)) if class == "ModuleScript" => {
                            let excluded = self.excluded(lua_state, &instance);
                            match excluded {
                                Ok(true) => {}
                                Ok(false) => self.candidates.push(instance),
                                Err(address) => return Outcome::Error(scan::finish(address)),
                            }
                        }
                        Ok(_) => {}
                        Err(address) => return Outcome::Error(scan::finish(address)),
                    }
                    if self.budget.tick() { return Outcome::Wait; }
                }
                4 => {
                    self.length = self.candidates.len();
                    if self.length == 0 {
                        let Some(table) = support::create_table(lua_state, 0, 0) else {
                            return Outcome::Done(0);
                        };
                        return done_cell(lua_state, &support::table_cell(table));
                    }
                    let Some(modules) = support::create_table(lua_state, self.length as i32, 0)
                        else { return Outcome::Done(0); };
                    let modules_cell = support::table_cell(modules);
                    let mut root = scan::Roots::new(lua_state);
                    if root.root(&modules_cell).is_none() { return Outcome::Done(0); }
                    self.modules = Some(modules_cell);
                    self.modules_root = Some(root);
                    let Some(candidates) = scan::build_sequence(lua_state, &self.candidates) else {
                        return Outcome::Done(0);
                    };
                    let mut root = scan::Roots::new(lua_state);
                    if root.root(&candidates).is_none() { return Outcome::Done(0); }
                    self.candidates_table = Some(candidates);
                    self.candidates_root = Some(root);
                    self.first = 1;
                    self.count = 0;
                    self.phase = 5;
                }
                5 => {
                    let Some(modules) = self.modules else { return Outcome::Done(0); };
                    let Some(candidates) = self.candidates_table else { return Outcome::Done(0); };
                    let arguments = [
                        candidates,
                        modules,
                        support::number_cell(self.first as f64),
                        support::number_cell(self.count as f64),
                        support::number_cell(self.length as f64),
                        support::boolean_cell(self.any_context),
                    ];
                    match scan::call_function(lua_state, self.bulk, &arguments) {
                        Ok(count) if count >= 1 => {
                            match support::result_cell(lua_state, 0)
                                .filter(|cell| scan::cell_tag(cell) == TAG_NUMBER) {
                                Some(value) => {
                                    self.count = scan::number_of(&value).unwrap_or(0.0) as usize;
                                }
                                None => {
                                    let reason = support::result_cell(lua_state, 1)
                                        .and_then(|cell| scan::string_text(&cell))
                                        .unwrap_or_else(|| "loaded-module cache scan failed".into());
                                    return Outcome::Error(scan::error_result(lua_state, &reason));
                                }
                            }
                        }
                        Ok(_) => {
                            return Outcome::Error(scan::error_result(lua_state,
                                "loaded-module cache scan failed"));
                        }
                        Err(address) => return Outcome::Error(scan::finish(address)),
                    }
                    self.first += 1024;
                    if self.first > self.length {
                        return done_cell(lua_state, &modules);
                    }
                    if self.budget.enabled() { return Outcome::Wait; }
                }
                _ => return Outcome::Done(0),
            }
        }
    }

    fn excluded(&self, lua_state: usize, instance: &Cell) -> Result<bool, usize> {
        if self.any_context { return Ok(false); }
        if let Some(core) = self.core_gui {
            if is_descendant_of(lua_state, instance, &core)? { return Ok(true); }
        }
        if let Some(core) = self.core_packages {
            if is_descendant_of(lua_state, instance, &core)? { return Ok(true); }
        }
        Ok(false)
    }
}

// ---------------------------------------------------------------------------
// getmenv
// ---------------------------------------------------------------------------

struct ModuleEnvJob {
    module: Cell,
    environments: Option<Cell>,
    values: Vec<Cell>,
    index: usize,
    roots: scan::Roots,
    budget: Budget,
}

impl ModuleEnvJob {
    fn advance(&mut self, lua_state: usize) -> Outcome {
        if self.environments.is_none() {
            let Some(provider) = support::global_function(lua_state,
                "__synx_gc_environments_raw") else {
                return Outcome::Error(scan::error_result(lua_state,
                    "getmenv: closure environment provider is unavailable"));
            };
            let count = match support::call_lua(lua_state, provider, &[]) {
                Ok(count) => count,
                Err(address) => return Outcome::Error(scan::finish(address)),
            };
            let table = if count >= 1 {
                support::result_cell(lua_state, 0)
                    .filter(|cell| scan::cell_tag(cell) == TAG_TABLE)
            } else { None };
            let Some(table) = table else {
                return Outcome::Error(scan::error_result(lua_state,
                    "getmenv: closure environment snapshot failed"));
            };
            if self.roots.root(&table).is_none() {
                return Outcome::Error(scan::error_result(lua_state,
                    "getmenv: closure environment snapshot failed"));
            }
            self.values = scan::array_items(scan::cell_address(&table));
            self.budget = Budget::new(lua_state, Some(self.values.len()));
            self.environments = Some(table);
        }
        loop {
            if self.index >= self.values.len() {
                return Outcome::Error(scan::error_result(lua_state,
                    "getmenv: ModuleScript has no loaded closure environment"));
            }
            let environment = self.values[self.index];
            self.index += 1;
            if scan::type_name(&environment) == "table" {
                match script_from_environment(lua_state, &environment) {
                    Ok(Some(script)) if instance_equal(&script, &self.module) => {
                        return done_cell(lua_state, &environment);
                    }
                    Ok(_) => {}
                    Err(address) => return Outcome::Error(scan::finish(address)),
                }
            }
            if self.budget.tick() { return Outcome::Wait; }
        }
    }
}

// ---------------------------------------------------------------------------
// getactors
// ---------------------------------------------------------------------------

struct ActorsJob {
    scan: InstanceScan,
    phase: u8,
    actors: Vec<Cell>,
    seen: HashSet<usize>,
    index: usize,
    budget: Budget,
}

impl ActorsJob {
    fn advance(&mut self, lua_state: usize) -> Outcome {
        loop {
            match self.phase {
                0 => match self.scan.step(lua_state) {
                    Ok(Progress::Wait) => return Outcome::Wait,
                    Ok(Progress::Done) => {
                        self.budget = Budget::new(lua_state, Some(self.scan.results.len()));
                        self.phase = 1;
                    }
                    Err(address) => return Outcome::Error(scan::finish(address)),
                },
                1 => {
                    if self.index >= self.scan.results.len() {
                        return match scan::build_sequence(lua_state, &self.actors) {
                            Some(table) => done_cell(lua_state, &table),
                            None => Outcome::Done(0),
                        };
                    }
                    let instance = self.scan.results[self.index];
                    self.index += 1;
                    match is_a(lua_state, &instance, "Actor") {
                        Ok(true) => {
                            if self.seen.insert(scan::cell_address(&instance)) {
                                self.actors.push(instance);
                            }
                        }
                        Ok(false) => {}
                        Err(address) => return Outcome::Error(scan::finish(address)),
                    }
                    if self.budget.tick() { return Outcome::Wait; }
                }
                _ => return Outcome::Done(0),
            }
        }
    }
}

// ---------------------------------------------------------------------------
// filtergc
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FilterKind { Table, Function, Thread, Userdata }

impl FilterKind {
    fn from_cell(cell: &Cell) -> Option<Self> {
        if scan::string_is(cell, "table") { Some(Self::Table) }
        else if scan::string_is(cell, "function") { Some(Self::Function) }
        else if scan::string_is(cell, "thread") { Some(Self::Thread) }
        else if scan::string_is(cell, "userdata") { Some(Self::Userdata) }
        else { None }
    }

    fn type_name(self) -> &'static str {
        match self {
            Self::Table => "table", Self::Function => "function",
            Self::Thread => "thread", Self::Userdata => "userdata",
        }
    }

    fn tag(self) -> u32 {
        match self {
            Self::Table => TAG_TABLE,
            Self::Function => TAG_FUNCTION,
            Self::Thread => TAG_THREAD,
            Self::Userdata => scan::TAG_USERDATA,
        }
    }

    fn schema(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Self::Table => &[
                ("Keys", "table"), ("Values", "table"), ("KeyValuePairs", "table"),
                ("Metatable", "table"), ("KeyTypes", "table"),
            ],
            Self::Function => &[
                ("Name", "string"), ("Constants", "table"), ("Upvalues", "table"),
                ("IgnoreSyn", "boolean"), ("IgnoreExecutor", "boolean"),
                ("IsCClosure", "boolean"), ("Proto", "function"), ("Environment", "table"),
                ("Hash", "string"), ("StartLine", "number"), ("ProtoCount", "number"),
                ("ParameterCount", "number"), ("IsVariadic", "boolean"),
                ("Script", "userdata"), ("ConstantCount", "number"),
                ("UpvalueCount", "number"),
            ],
            Self::Thread => &[("IgnoreSyn", "boolean"), ("IgnoreExecutor", "boolean")],
            Self::Userdata => &[
                ("Typeof", "string"), ("HasMetatable", "boolean"), ("MetatableKeys", "table"),
            ],
        }
    }
}

#[derive(Default)]
struct FilterOptions {
    keys: Option<Cell>,
    values: Option<Cell>,
    key_value_pairs: Option<Cell>,
    metatable: Option<Cell>,
    key_types: Option<Cell>,
    name: Option<Cell>,
    constants: Option<Cell>,
    upvalues: Option<Cell>,
    ignore_syn: Option<bool>,
    ignore_executor: Option<bool>,
    is_cclosure: Option<bool>,
    proto: Option<Cell>,
    environment: Option<Cell>,
    hash: Option<Cell>,
    start_line: Option<f64>,
    proto_count: Option<f64>,
    parameter_count: Option<f64>,
    is_variadic: Option<bool>,
    script: Option<Cell>,
    constant_count: Option<f64>,
    upvalue_count: Option<f64>,
    type_of: Option<Cell>,
    has_metatable: Option<bool>,
    metatable_keys: Option<Cell>,
}

fn option_slot<'a>(options: &'a mut FilterOptions, name: &str) -> Option<&'a mut Option<Cell>> {
    match name {
        "Keys" => Some(&mut options.keys),
        "Values" => Some(&mut options.values),
        "KeyValuePairs" => Some(&mut options.key_value_pairs),
        "Metatable" => Some(&mut options.metatable),
        "KeyTypes" => Some(&mut options.key_types),
        "Name" => Some(&mut options.name),
        "Constants" => Some(&mut options.constants),
        "Upvalues" => Some(&mut options.upvalues),
        "Proto" => Some(&mut options.proto),
        "Environment" => Some(&mut options.environment),
        "Hash" => Some(&mut options.hash),
        "Script" => Some(&mut options.script),
        "Typeof" => Some(&mut options.type_of),
        "MetatableKeys" => Some(&mut options.metatable_keys),
        _ => None,
    }
}

fn is_c_closure(cell: &Cell) -> bool {
    if scan::cell_tag(cell) != TAG_FUNCTION { return false; }
    let closure = scan::cell_address(cell);
    plausible_ptr(closure)
        && read_u8(closure + guest::layout::CLOSURE_IS_C) == Some(1)
}

fn debug_function(lua_state: usize, name: &str) -> Option<usize> {
    support::global_table(lua_state, "debug")
        .and_then(|debug| support::table_field_function(debug, name))
}

fn debug_call(lua_state: usize, name: &str, arguments: &[Cell]) -> Result<Vec<Cell>, usize> {
    let function = debug_function(lua_state, name).ok_or(0usize)?;
    let count = support::call_lua(lua_state, function, arguments)?;
    (0..count).map(|index| support::result_cell(lua_state, index)).collect::<Option<Vec<_>>>()
        .ok_or(0)
}

fn global_call(lua_state: usize, name: &str, arguments: &[Cell])
    -> Result<Vec<Cell>, usize> {
    let function = support::global_function(lua_state, name).ok_or(0usize)?;
    let count = support::call_lua(lua_state, function, arguments)?;
    (0..count).map(|index| support::result_cell(lua_state, index)).collect::<Option<Vec<_>>>()
        .ok_or(0)
}

fn first_result(results: &[Cell]) -> Cell {
    results.first().copied().unwrap_or_else(support::nil_cell)
}

fn text_cell(lua_state: usize, text: &str) -> Option<Cell> {
    support::push_text(lua_state, text)
}

fn filter_matches(lua_state: usize, kind: FilterKind, options: &FilterOptions,
    ignore_executor: bool, value: &Cell) -> Result<bool, usize> {
    match kind {
        FilterKind::Table => table_matches(lua_state, options, value),
        FilterKind::Function => function_matches(lua_state, options, ignore_executor, value),
        FilterKind::Thread => thread_matches(lua_state, options, ignore_executor, value),
        FilterKind::Userdata => userdata_matches(lua_state, options, value),
    }
}

fn table_matches(lua_state: usize, options: &FilterOptions, value: &Cell)
    -> Result<bool, usize> {
    let table = scan::cell_address(value);
    if let Some(keys) = options.keys {
        if !includes_table(table, &keys, true)? { return Ok(false); }
    }
    if let Some(values) = options.values {
        if !includes_table(table, &values, false)? { return Ok(false); }
    }
    if let Some(key_types) = options.key_types {
        let mut failed = false;
        let _ = scan::each_entry(scan::cell_address(&key_types), |key, wanted| {
            let Some(stored) = scan::raw_get(table, key) else { failed = true; return false; };
            let Some(wanted) = scan::string_text(wanted) else { failed = true; return false; };
            if scan::type_name(&stored) != wanted { failed = true; return false; }
            true
        });
        if failed { return Ok(false); }
    }
    if let Some(pairs) = options.key_value_pairs {
        let mut failed = false;
        let _ = scan::each_entry(scan::cell_address(&pairs), |wanted_key, wanted_value| {
            let key_type = scan::type_name(wanted_key);
            if key_type != "number" && key_type != "vector" {
                let Some(stored) = scan::raw_get(table, wanted_key) else {
                    failed = true; return false;
                };
                if !scan::filter_equal(&stored, wanted_value) { failed = true; return false; }
                return true;
            }
            let mut found = false;
            let _ = scan::each_entry(table, |key, item| {
                if scan::filter_equal(key, wanted_key) && scan::filter_equal(item, wanted_value) {
                    found = true;
                    return false;
                }
                true
            });
            if !found { failed = true; return false; }
            true
        });
        if failed { return Ok(false); }
    }
    let Some(metatable) = options.metatable else { return Ok(true); };
    let getmetatable = support::global_function(lua_state, "getmetatable").ok_or(0usize)?;
    let count = support::call_lua(lua_state, getmetatable, &[*value])?;
    let resolved = if count >= 1 { support::result_cell(lua_state, 0) } else { None };
    let Some(resolved) = resolved.filter(|cell| !scan::is_nil(cell)) else { return Ok(false); };
    let getrawmetatable = support::global_function(lua_state, "getrawmetatable").ok_or(0usize)?;
    let count = support::call_lua(lua_state, getrawmetatable, &[*value])?;
    let raw = if count >= 1 { support::result_cell(lua_state, 0) } else { None };
    let _ = resolved;
    Ok(raw.is_some_and(|raw| scan::raw_equal(&raw, &metatable)))
}

fn includes_table(table: usize, requested: &Cell, keys: bool)
    -> Result<bool, usize> {
    let mut failed = false;
    let _ = scan::each_entry(scan::cell_address(requested), |_, wanted| {
        match contains_value(table, wanted, keys) {
            Ok(true) => true,
            Ok(false) => { failed = true; false }
            Err(_) => { failed = true; false }
        }
    });
    Ok(!failed)
}

fn contains_value(table: usize, wanted: &Cell, keys: bool)
    -> Result<bool, usize> {
    let type_name = scan::type_name(wanted);
    if keys && type_name != "number" && type_name != "vector" {
        return Ok(scan::raw_get(table, wanted).is_some());
    }
    let mut found = false;
    let _ = scan::each_entry(table, |key, value| {
        let candidate = if keys { key } else { value };
        if scan::filter_equal(candidate, wanted) { found = true; return false; }
        true
    });
    Ok(found)
}

fn function_matches(lua_state: usize, options: &FilterOptions, ignore_executor: bool,
    value: &Cell) -> Result<bool, usize> {
    if let Some(name) = options.name {
        let results = debug_call(lua_state, "info", &[*value, text_cell(lua_state, "n")
            .unwrap_or_else(support::nil_cell)])?;
        if !scan::raw_equal(&first_result(&results), &name) { return Ok(false); }
    }
    let costs = options.constants.is_some() || options.upvalues.is_some()
        || options.hash.is_some() || options.proto.is_some()
        || options.proto_count.is_some() || options.constant_count.is_some()
        || options.upvalue_count.is_some();
    if costs && is_c_closure(value) { return Ok(false); }
    if ignore_executor {
        if let Some(check) = support::global_function(lua_state, "isexecutorclosure") {
            if let Some(results) = scan::pcall_function(lua_state, check, &[*value]) {
                let ok = results.first().is_some_and(scan::truthy);
                let owned = results.get(1).is_some_and(|cell| scan::truthy(cell)
                    && scan::type_name(cell) == "boolean");
                if ok && owned { return Ok(false); }
            }
        }
    }
    if let Some(wanted) = options.is_cclosure {
        if is_c_closure(value) != wanted { return Ok(false); }
    }
    if let Some(line) = options.start_line {
        let results = debug_call(lua_state, "info", &[*value, text_cell(lua_state, "l")
            .unwrap_or_else(support::nil_cell)])?;
        let actual = first_result(&results);
        if scan::number_of(&actual) != Some(line) { return Ok(false); }
    }
    if options.parameter_count.is_some() || options.is_variadic.is_some() {
        let results = debug_call(lua_state, "info", &[*value, text_cell(lua_state, "a")
            .unwrap_or_else(support::nil_cell)])?;
        if let Some(wanted) = options.parameter_count {
            if scan::number_of(&first_result(&results)) != Some(wanted) {
                return Ok(false);
            }
        }
        if let Some(wanted) = options.is_variadic {
            let actual = results.get(1).is_some_and(scan::truthy);
            if actual != wanted { return Ok(false); }
        }
    }
    if let Some(wanted) = options.proto_count {
        let results = global_call(lua_state, "__synx_debug_numprotos", &[*value])?;
        if scan::number_of(&first_result(&results)) != Some(wanted) { return Ok(false); }
    }
    if let Some(wanted) = options.constant_count {
        let results = global_call(lua_state, "__synx_debug_numconstants", &[*value])?;
        if scan::number_of(&first_result(&results)) != Some(wanted) { return Ok(false); }
    }
    if let Some(wanted) = options.upvalue_count {
        let results = global_call(lua_state, "__synx_debug_nups", &[*value])?;
        if scan::number_of(&first_result(&results)) != Some(wanted) { return Ok(false); }
    }
    if let Some(wanted) = options.environment {
        let getfenv = support::global_function(lua_state, "getfenv").ok_or(0usize)?;
        let count = support::call_lua(lua_state, getfenv, &[*value])?;
        let actual = if count >= 1 { support::result_cell(lua_state, 0) } else { None };
        if !actual.is_some_and(|actual| scan::raw_equal(&actual, &wanted)) {
            return Ok(false);
        }
    }
    if let Some(wanted) = options.script {
        let getfenv = support::global_function(lua_state, "getfenv").ok_or(0usize)?;
        let results = match scan::pcall_function(lua_state, getfenv, &[*value]) {
            Some(results) => results,
            None => return Ok(false),
        };
        let ok = results.first().is_some_and(scan::truthy);
        let environment = results.get(1).copied()
            .filter(|cell| scan::type_name(cell) == "table");
        let Some(environment) = environment else { return Ok(false); };
        if !ok { return Ok(false); }
        let script = scan::raw_get_string(scan::cell_address(&environment), b"script");
        if !script.is_some_and(|script| scan::raw_equal(&script, &wanted)) {
            return Ok(false);
        }
    }
    if let Some(proto) = options.proto {
        let equal_proto = support::global_function(lua_state,
            "__synx_debug_equalproto").ok_or(0usize)?;
        let count = support::call_lua(lua_state, equal_proto, &[*value, proto])?;
        if count < 1 || !support::result_cell(lua_state, 0).is_some_and(|cell| scan::truthy(&cell)) {
            return Ok(false);
        }
    }
    if let Some(constants) = options.constants {
        if has_entries(constants) {
            if is_c_closure(value) { return Ok(false); }
            let results = debug_call(lua_state, "getconstants", &[*value])?;
            let provided = first_result(&results);
            if scan::cell_tag(&provided) != TAG_TABLE
                || !includes_table(scan::cell_address(&provided), &constants, false)? {
                return Ok(false);
            }
        }
    }
    if let Some(upvalues) = options.upvalues {
        if has_entries(upvalues) {
            let results = debug_call(lua_state, "getupvalues", &[*value])?;
            let provided = first_result(&results);
            if scan::cell_tag(&provided) != TAG_TABLE
                || !includes_table(scan::cell_address(&provided), &upvalues, false)? {
                return Ok(false);
            }
        }
    }
    if let Some(wanted) = options.hash {
        if is_c_closure(value) { return Ok(false); }
        let results = global_call(lua_state, "getfunctionhash", &[*value])?;
        if !scan::raw_equal(&first_result(&results), &wanted) { return Ok(false); }
    }
    Ok(true)
}

fn has_entries(table: Cell) -> bool {
    match scan::table_next(scan::cell_address(&table), None) {
        Ok(entry) => entry.is_some(),
        Err(()) => false,
    }
}

fn thread_matches(lua_state: usize, options: &FilterOptions, ignore_executor: bool,
    value: &Cell) -> Result<bool, usize> {
    if !ignore_executor {
        let _ = options;
        return Ok(true);
    }
    match scan::pcall_global(lua_state, "getscriptfromthread", &[*value]) {
        Some(results) => {
            let ok = results.first().is_some_and(scan::truthy);
            let script = results.get(1).copied();
            Ok(ok && script.is_some_and(|script| !scan::is_nil(&script)))
        }
        None => Ok(false),
    }
}

fn userdata_matches(lua_state: usize, options: &FilterOptions, value: &Cell)
    -> Result<bool, usize> {
    if let Some(wanted) = options.type_of {
        let actual = lua_typeof(lua_state, value)?;
        let wanted = scan::string_text(&wanted).unwrap_or_default();
        if actual != wanted { return Ok(false); }
    }
    if options.has_metatable.is_none() && options.metatable_keys.is_none() {
        return Ok(true);
    }
    let Some(results) = scan::pcall_global(lua_state, "getrawmetatable", &[*value]) else {
        return Ok(false);
    };
    let ok = results.first().is_some_and(scan::truthy);
    if !ok { return Ok(false); }
    let metatable = results.get(1).copied();
    if let Some(wanted) = options.has_metatable {
        let present = metatable.is_some_and(|cell| !scan::is_nil(&cell));
        if present != wanted { return Ok(false); }
    }
    if let Some(keys) = options.metatable_keys {
        let Some(metatable) = metatable.filter(|cell| scan::cell_tag(cell) == TAG_TABLE) else {
            return Ok(false);
        };
        let metatable = scan::cell_address(&metatable);
        let mut failed = false;
        let _ = scan::each_entry(scan::cell_address(&keys), |_, key| {
            if scan::raw_get(metatable, key).is_none() { failed = true; return false; }
            true
        });
        if failed { return Ok(false); }
    }
    Ok(true)
}

struct FilterGcJob {
    kind: FilterKind,
    options: FilterOptions,
    ignore_executor: bool,
    return_one: bool,
    snapshot: Cell,
    snapshot_len: usize,
    index: usize,
    seen: HashSet<usize>,
    results: Vec<Cell>,
    /// Held for its Drop: releases the keepalive roots when the job ends.
    #[allow(dead_code)]
    roots: scan::Roots,
    budget: Budget,
}

impl FilterGcJob {
    fn advance(&mut self, lua_state: usize) -> Outcome {
        loop {
            if self.index >= self.snapshot_len { return self.finish(lua_state); }
            self.index += 1;
            let Some((value, tag)) = support::lookup_number_field(
                scan::cell_address(&self.snapshot), self.index) else { continue; };
            let value = support::cell_from(value, tag);
            let selected = scan::cell_tag(&value) == self.kind.tag()
                && scan::type_name(&value) == self.kind.type_name();
            if !selected {
                if self.budget.tick() { return Outcome::Wait; }
                continue;
            }
            if !self.seen.insert(scan::cell_address(&value)) {
                if self.budget.tick() { return Outcome::Wait; }
                continue;
            }
            match filter_matches(lua_state, self.kind, &self.options, self.ignore_executor,
                &value) {
                Ok(true) => {
                    if self.return_one { return done_cell(lua_state, &value); }
                    if self.results.len() >= MAX_RESULTS {
                        return Outcome::Error(scan::error_result(lua_state,
                            "filtergc result is too large"));
                    }
                    self.results.push(value);
                }
                Ok(false) => {}
                Err(address) => return Outcome::Error(scan::finish(address)),
            }
            if self.budget.tick() { return Outcome::Wait; }
        }
    }

    fn finish(&mut self, lua_state: usize) -> Outcome {
        if self.return_one {
            if support::push_nil(lua_state) == 1 { Outcome::Done(1) } else { Outcome::Done(0) }
        } else {
            match scan::build_sequence(lua_state, &self.results) {
                Some(table) => done_cell(lua_state, &table),
                None => Outcome::Done(0),
            }
        }
    }
}

fn decode_options(lua_state: usize, kind: FilterKind, options: usize)
    -> Result<FilterOptions, i32> {
    let mut decoded = FilterOptions::default();
    let schema = kind.schema();
    let mut failure: Option<i32> = None;
    let iteration = scan::each_entry(options, |key, value| {
        let name = scan::string_text(key);
        let Some(name) = name.filter(|name| schema.iter().any(|(option, _)| option == name))
            else {
            let text = scan::tostring(lua_state, key);
            failure = Some(scan::error_result(lua_state,
                &format!("unsupported filtergc option: {text}")));
            return false;
        };
        let expected = schema.iter().find(|(option, _)| *option == name).map(|(_, t)| *t)
            .unwrap_or("nil");
        if scan::type_name(value) != expected {
            let text = scan::tostring(lua_state, key);
            failure = Some(scan::error_result(lua_state,
                &format!("invalid filtergc option type: {text}")));
            return false;
        }
        if let Some(slot) = option_slot(&mut decoded, &name) { *slot = Some(*value); }
        match name.as_str() {
            "IgnoreSyn" => decoded.ignore_syn = scan::boolean_of(value),
            "IgnoreExecutor" => decoded.ignore_executor = scan::boolean_of(value),
            "IsCClosure" => decoded.is_cclosure = scan::boolean_of(value),
            "IsVariadic" => decoded.is_variadic = scan::boolean_of(value),
            "HasMetatable" => decoded.has_metatable = scan::boolean_of(value),
            "StartLine" => decoded.start_line = scan::number_of(value),
            "ProtoCount" => decoded.proto_count = scan::number_of(value),
            "ParameterCount" => decoded.parameter_count = scan::number_of(value),
            "ConstantCount" => decoded.constant_count = scan::number_of(value),
            "UpvalueCount" => decoded.upvalue_count = scan::number_of(value),
            _ => {}
        }
        true
    });
    if let Some(code) = failure { return Err(code); }
    if iteration.is_err() { return Err(scan::error_result(lua_state, "invalid filtergc options")); }
    if let Some(proto) = decoded.proto {
        if let Some(code) = filtergc_proto_check(lua_state, &proto) { return Err(code); }
    }
    if let Some(hash) = decoded.hash {
        let _ = hash;
        if support::global_function(lua_state, "getfunctionhash").is_none() {
            return Err(scan::error_result(lua_state,
                "filtergc Hash requires a native getfunctionhash backend"));
        }
    }
    if let Some(proto_count) = decoded.proto_count {
        if proto_count < 0.0 || proto_count % 1.0 != 0.0 {
            return Err(scan::error_result(lua_state,
                "filtergc ProtoCount must be a nonnegative integer"));
        }
        if support::global_function(lua_state, "__synx_debug_numprotos").is_none() {
            return Err(scan::error_result(lua_state,
                "filtergc ProtoCount requires native prototype metadata"));
        }
    }
    if let Some(count) = decoded.parameter_count {
        if count < 0.0 || count % 1.0 != 0.0 {
            return Err(scan::error_result(lua_state,
                "filtergc ParameterCount must be a nonnegative integer"));
        }
    }
    if let Some(count) = decoded.constant_count {
        if count < 0.0 || count % 1.0 != 0.0 {
            return Err(scan::error_result(lua_state,
                "filtergc ConstantCount must be a nonnegative integer"));
        }
    }
    if let Some(count) = decoded.upvalue_count {
        if count < 0.0 || count % 1.0 != 0.0 {
            return Err(scan::error_result(lua_state,
                "filtergc UpvalueCount must be a nonnegative integer"));
        }
    }
    if let Some(line) = decoded.start_line {
        if line % 1.0 != 0.0 {
            return Err(scan::error_result(lua_state,
                "filtergc StartLine must be an integer"));
        }
    }
    if let (Some(syn), Some(executor)) = (decoded.ignore_syn, decoded.ignore_executor) {
        if syn != executor {
            return Err(scan::error_result(lua_state,
                "filtergc IgnoreSyn and IgnoreExecutor disagree"));
        }
    }
    Ok(decoded)
}

fn filtergc_proto_check(lua_state: usize, proto: &Cell) -> Option<i32> {
    if is_c_closure(proto) {
        return Some(scan::error_result(lua_state,
            "filtergc Proto must be a Luau function"));
    }
    if support::global_function(lua_state, "__synx_debug_equalproto").is_none() {
        return Some(scan::error_result(lua_state,
            "filtergc prototype identity backend is unavailable"));
    }
    None
}

// ---------------------------------------------------------------------------
// Public entries: simple instance scans
// ---------------------------------------------------------------------------

struct InstancesJob { scan: InstanceScan }

impl InstancesJob {
    fn advance(&mut self, lua_state: usize) -> Outcome {
        match self.scan.step(lua_state) {
            Ok(Progress::Wait) => Outcome::Wait,
            Ok(Progress::Done) => match scan::build_sequence(lua_state, &self.scan.results) {
                Some(table) => done_cell(lua_state, &table),
                None => Outcome::Done(0),
            },
            Err(address) => Outcome::Error(scan::finish(address)),
        }
    }
}

unsafe extern "sysv64" fn getinstances_native(lua_state: usize) -> i32 {
    let _fs = scan::FsRestore::new();
    scan::run(lua_state, InstancesJob {
        scan: InstanceScan::new(lua_state, InstanceMode::All),
    })
}

unsafe extern "sysv64" fn getnilinstances_native(lua_state: usize) -> i32 {
    let _fs = scan::FsRestore::new();
    scan::run(lua_state, InstancesJob {
        scan: InstanceScan::new(lua_state, InstanceMode::Nil),
    })
}

unsafe extern "sysv64" fn getactors_native(lua_state: usize) -> i32 {
    let _fs = scan::FsRestore::new();
    scan::run(lua_state, ActorsJob {
        scan: InstanceScan::new(lua_state, InstanceMode::All),
        phase: 0,
        actors: Vec::new(),
        seen: HashSet::new(),
        index: 0,
        budget: Budget::new(lua_state, None),
    })
}

// ---------------------------------------------------------------------------
// Public entries: scripts and modules
// ---------------------------------------------------------------------------

unsafe extern "sysv64" fn getscripts_native(lua_state: usize) -> i32 {
    let _fs = scan::FsRestore::new();
    let include_core = support::argument_cell(lua_state, 1)
        .is_some_and(|cell| scan::truthy(&cell));
    scan::run(lua_state, ScriptsJob {
        phase: 0,
        include_core,
        scan: InstanceScan::new(lua_state, InstanceMode::All),
        core_gui: None,
        core_packages: None,
        client_context: None,
        scripts: Vec::new(),
        index: 0,
        budget: Budget::new(lua_state, None),
    })
}

unsafe extern "sysv64" fn getmodules_native(lua_state: usize) -> i32 {
    let _fs = scan::FsRestore::new();
    let include_core = support::argument_cell(lua_state, 1)
        .is_some_and(|cell| scan::truthy(&cell));
    scan::run(lua_state, ModulesJob {
        phase: 0,
        descendants: Vec::new(),
        index: 0,
        modules: Vec::new(),
        core_gui: None,
        core_packages: None,
        include_core,
        budget: Budget::new(lua_state, None),
    })
}

unsafe extern "sysv64" fn getloadedmodules_native(lua_state: usize) -> i32 {
    let _fs = scan::FsRestore::new();
    let include_core = support::argument_cell(lua_state, 1).unwrap_or_else(support::nil_cell);
    let any_context = if scan::is_nil(&include_core) {
        false
    } else if let Some(value) = scan::boolean_of(&include_core) {
        value
    } else {
        return scan::error_result(lua_state, "getloadedmodules include_core must be a boolean");
    };
    scan::run(lua_state, LoadedModulesJob {
        phase: 0,
        scan: None,
        instances: Vec::new(),
        index: 0,
        candidates: Vec::new(),
        modules: None,
        modules_root: None,
        candidates_table: None,
        candidates_root: None,
        core_gui: None,
        core_packages: None,
        any_context,
        bulk: 0,
        first: 1,
        count: 0,
        length: 0,
        budget: Budget::fixed(lua_state, MODULE_SCAN_BATCH,
            Duration::from_secs_f64(SCRIPT_SCAN_YIELD_SECONDS)),
    })
}

// ---------------------------------------------------------------------------
// Public entries: thread scans
// ---------------------------------------------------------------------------

unsafe extern "sysv64" fn getrunningscripts_native(lua_state: usize) -> i32 {
    let _fs = scan::FsRestore::new();
    let game = match support::global_value(lua_state, "game") {
        Some(game) => game,
        None => return scan::error_result(lua_state, "game is unavailable"),
    };
    let core_gui = match get_service(lua_state, &game, "CoreGui") {
        Ok(value) => value,
        Err(address) => return scan::finish(address),
    };
    let core_packages = match get_service(lua_state, &game, "CorePackages") {
        Ok(value) => value,
        Err(address) => return scan::finish(address),
    };
    let include_core = support::argument_cell(lua_state, 1)
        .is_some_and(|cell| scan::truthy(&cell));
    scan::run(lua_state, ThreadJob {
        walker: ThreadWalker::new(lua_state),
        mode: ThreadMode::RunningScripts {
            include_core, core_gui, core_packages, seen: HashSet::new(), scripts: Vec::new(),
        },
        result: None,
        roots: scan::Roots::new(lua_state),
    })
}

fn script_thread_job(lua_state: usize, mode: ThreadMode) -> i32 {
    let mut roots = scan::Roots::new(lua_state);
    match &mode {
        ThreadMode::ScriptThread { script } | ThreadMode::ScriptEnv { script } => {
            roots.root(script);
        }
        ThreadMode::RunningScripts { .. } => {}
    }
    scan::run(lua_state, ThreadJob {
        walker: ThreadWalker::new(lua_state),
        mode,
        result: None,
        roots,
    })
}

unsafe extern "sysv64" fn getscriptthread_native(lua_state: usize) -> i32 {
    let _fs = scan::FsRestore::new();
    let script = support::argument_cell(lua_state, 1).unwrap_or_else(support::nil_cell);
    if !is_instance(&script) {
        return scan::error_result(lua_state, "getscriptthread expects a script Instance");
    }
    let class_ok = (|| -> Result<bool, usize> {
        for class in ["LocalScript", "Script", "ModuleScript", "CoreScript"] {
            if is_a(lua_state, &script, class)? { return Ok(true); }
        }
        Ok(false)
    })();
    match class_ok {
        Ok(true) => {}
        Ok(false) => return scan::error_result(lua_state,
            "getscriptthread expects a script Instance"),
        Err(address) => return scan::finish(address),
    }
    if support::global_function(lua_state, "__synx_getscriptfromthread_raw").is_none() {
        return scan::error_result(lua_state, "thread script provider is unavailable");
    }
    script_thread_job(lua_state, ThreadMode::ScriptThread { script })
}

unsafe extern "sysv64" fn getsenv_native(lua_state: usize) -> i32 {
    let _fs = scan::FsRestore::new();
    let script = support::argument_cell(lua_state, 1).unwrap_or_else(support::nil_cell);
    if !is_instance(&script) {
        return scan::error_result(lua_state, "getsenv expects a LocalScript or Script");
    }
    let class_ok = (|| -> Result<bool, usize> {
        Ok(is_a(lua_state, &script, "LocalScript")? || is_a(lua_state, &script, "Script")?)
    })();
    match class_ok {
        Ok(true) => {}
        Ok(false) => return scan::error_result(lua_state,
            "getsenv expects a LocalScript or Script"),
        Err(address) => return scan::finish(address),
    }
    script_thread_job(lua_state, ThreadMode::ScriptEnv { script })
}

unsafe extern "sysv64" fn getmenv_native(lua_state: usize) -> i32 {
    let _fs = scan::FsRestore::new();
    let module = support::argument_cell(lua_state, 1).unwrap_or_else(support::nil_cell);
    if !is_instance(&module) {
        return scan::error_result(lua_state, "getmenv expects a ModuleScript");
    }
    match class_name(lua_state, &module) {
        Ok(Some(class)) if class == "ModuleScript" => {}
        Ok(_) => return scan::error_result(lua_state, "getmenv expects a ModuleScript"),
        Err(address) => return scan::finish(address),
    }
    let mut roots = scan::Roots::new(lua_state);
    roots.root(&module);
    scan::run(lua_state, ModuleEnvJob {
        module,
        environments: None,
        values: Vec::new(),
        index: 0,
        roots,
        budget: Budget::new(lua_state, None),
    })
}

// ---------------------------------------------------------------------------
// Public entries: filtergc
// ---------------------------------------------------------------------------

unsafe extern "sysv64" fn filtergc_native(lua_state: usize) -> i32 {
    let _fs = scan::FsRestore::new();
    match start_filtergc(lua_state) {
        Ok(job) => scan::run(lua_state, job),
        Err(code) => code,
    }
}

fn start_filtergc(lua_state: usize) -> Result<FilterGcJob, i32> {
    let kind_cell = support::argument_cell(lua_state, 1).unwrap_or_else(support::nil_cell);
    let Some(kind) = FilterKind::from_cell(&kind_cell) else {
        return Err(scan::error_result(lua_state,
            "filtergc type must be 'table', 'function', 'thread', or 'userdata'"));
    };
    let options_cell = support::argument_cell(lua_state, 2).unwrap_or_else(support::nil_cell);
    if scan::cell_tag(&options_cell) != TAG_TABLE {
        return Err(scan::error_result(lua_state, "filtergc options must be a table"));
    }
    let return_one = match support::argument_cell(lua_state, 3) {
        None => false,
        Some(cell) if scan::is_nil(&cell) => false,
        Some(cell) => match scan::boolean_of(&cell) {
            Some(value) => value,
            None => return Err(scan::error_result(lua_state,
                "filtergc return_one must be a boolean")),
        },
    };
    let options = decode_options(lua_state, kind, scan::cell_address(&options_cell))?;
    let ignore_executor = options.ignore_executor.or(options.ignore_syn).unwrap_or(true);
    let mut roots = scan::Roots::new(lua_state);
    // Nested calls clobber the argument slots; the options table (and every
    // value inside it) must stay rooted for the whole scan.
    if roots.root(&options_cell).is_none() {
        return Err(scan::error_result(lua_state, "filtergc options could not be rooted"));
    }
    let objects = gc::snapshot_objects(lua_state, kind == FilterKind::Table)
        .map_err(|reason| scan::error_result(lua_state, &reason))?;
    let values: Vec<Cell> = objects.into_iter()
        .filter(|(_, tag)| *tag as u32 == kind.tag())
        .map(|(object, tag)| support::cell_from(object, tag as u32))
        .collect();
    let snapshot_len = values.len();
    let Some(snapshot) = scan::build_sequence(lua_state, &values) else {
        return Err(scan::error_result(lua_state, "native GC snapshot failed"));
    };
    if roots.root(&snapshot).is_none() {
        return Err(scan::error_result(lua_state, "native GC snapshot failed"));
    }
    Ok(FilterGcJob {
        kind, options, ignore_executor, return_one, snapshot, snapshot_len,
        index: 0, seen: HashSet::new(), results: Vec::new(), roots,
        budget: Budget::new(lua_state, Some(snapshot_len)),
    })
}

// ---------------------------------------------------------------------------
// getmodules' iterator: a native closure with its own yield continuation
// ---------------------------------------------------------------------------

static ITER_CONTINUATION: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static ITERATOR_CALLBACK: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static META_CALLBACK: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

#[derive(Default)]
struct ModulesIterState {
    index: usize,
    clock: f64,
    started: bool,
    can_yield: Option<bool>,
    list: usize,
}

fn module_iter_states() -> &'static Mutex<HashMap<usize, ModulesIterState>> {
    static STATES: OnceLock<Mutex<HashMap<usize, ModulesIterState>>> = OnceLock::new();
    STATES.get_or_init(|| Mutex::new(HashMap::new()))
}

fn iterator_list(lua_state: usize) -> Option<Cell> {
    let closure = support::current_closure(lua_state)?;
    support::upvalue(closure, 0).filter(|cell| scan::cell_tag(cell) == TAG_TABLE)
}

fn locate_previous(list: usize, previous: &Cell) -> usize {
    match scan::table_next(list, Some(previous)) {
        Ok(Some((key, _))) => scan::number_of(&key).map(|number| number as usize).unwrap_or(0),
        _ => 0,
    }
}

fn iter_step(lua_state: usize, resumed: bool) -> i32 {
    let list = if resumed {
        let stored = module_iter_states().lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .get(&lua_state).map(|state| state.list).filter(|&list| list != 0);
        match stored.or_else(|| iterator_list(lua_state).map(|cell| scan::cell_address(&cell))) {
            Some(list) => list,
            None => return 0,
        }
    } else {
        let Some(list) = iterator_list(lua_state) else { return 0; };
        let list = scan::cell_address(&list);
        module_iter_states().lock().unwrap_or_else(|poison| poison.into_inner())
            .entry(lua_state).or_default().list = list;
        list
    };
    if !resumed {
        let previous = support::argument_cell(lua_state, 2)
            .unwrap_or_else(support::nil_cell);
        let mut states = module_iter_states().lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let state = states.entry(lua_state).or_default();
        if scan::is_nil(&previous) {
            state.index = 0;
        } else if let Some(number) = scan::number_of(&previous) {
            if number != state.index as f64 {
                state.index = locate_previous(list, &previous);
            }
        } else {
            state.index = locate_previous(list, &previous);
        }
        drop(states);
        let can_yield = can_yield_script_scan(lua_state);
        let clock = os_clock(lua_state).unwrap_or(0.0);
        let should_wait = {
            let mut states = module_iter_states().lock()
                .unwrap_or_else(|poison| poison.into_inner());
            let state = states.entry(lua_state).or_default();
            state.can_yield = Some(can_yield);
            if !state.started {
                state.started = true;
                state.clock = clock;
                false
            } else if can_yield && clock - state.clock >= SCRIPT_SCAN_YIELD_SECONDS {
                state.clock = clock;
                true
            } else {
                false
            }
        };
        if should_wait {
            // If the wait is refused the scan simply keeps going; the clock is
            // reset either way so it does not retry every item.
            let _ = task_wait(lua_state);
            let clock = os_clock(lua_state).unwrap_or(0.0);
            let mut states = module_iter_states().lock()
                .unwrap_or_else(|poison| poison.into_inner());
            if let Some(state) = states.get_mut(&lua_state) { state.clock = clock; }
        }
    } else {
        let clock = os_clock(lua_state).unwrap_or(0.0);
        let mut states = module_iter_states().lock()
            .unwrap_or_else(|poison| poison.into_inner());
        if let Some(state) = states.get_mut(&lua_state) { state.clock = clock; }
    }
    let index = {
        let mut states = module_iter_states().lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let state = states.entry(lua_state).or_default();
        state.index += 1;
        state.index
    };
    match support::lookup_number_field(list, index) {
        Some((value, tag)) => {
            let key_pushed = support::push_number(lua_state, index as f64);
            let value_pushed = support::push_cell(lua_state, &support::cell_from(value, tag));
            if key_pushed == 1 && value_pushed {
                2
            } else {
                0
            }
        }
        None => {
            module_iter_states().lock()
                .unwrap_or_else(|poison| poison.into_inner()).remove(&lua_state);
            support::push_nil(lua_state)
        }
    }
}

unsafe extern "sysv64" fn modules_iter_native(lua_state: usize) -> i32 {
    let _fs = scan::FsRestore::new();
    iter_step(lua_state, false)
}

unsafe extern "sysv64" fn modules_iter_continue(lua_state: usize, status: i32) -> i32 {
    let _fs = scan::FsRestore::new();
    if status != 0 {
        module_iter_states().lock()
            .unwrap_or_else(|poison| poison.into_inner()).remove(&lua_state);
        return -3;
    }
    iter_step(lua_state, true)
}

unsafe extern "sysv64" fn modules_iter_meta_native(lua_state: usize) -> i32 {
    let _fs = scan::FsRestore::new();
    let Some(list) = support::argument_cell(lua_state, 1)
        .filter(|cell| scan::cell_tag(cell) == TAG_TABLE) else {
        return 0;
    };
    let callback = ITERATOR_CALLBACK.load(std::sync::atomic::Ordering::Acquire);
    let continuation = ITER_CONTINUATION.load(std::sync::atomic::Ordering::Acquire);
    if scan::push_native(lua_state, callback, c"__synx_modules_iterator", &[list],
        continuation).is_none() { return 0; }
    if support::push_nil(lua_state) != 1 { return 0; }
    if support::push_nil(lua_state) != 1 { return 0; }
    3
}

/// Creates the `__iter` metamethod closure and returns its cell.
fn modules_iter_meta(lua_state: usize) -> Option<Cell> {
    let callback = META_CALLBACK.load(std::sync::atomic::Ordering::Acquire);
    let continuation = scan::continuation();
    let closure = scan::push_native(lua_state, callback, c"__synx_modules_iter_meta", &[],
        continuation)?;
    Some(support::cell_from(closure, TAG_FUNCTION))
}

// ---------------------------------------------------------------------------
// Instance cache, cloneref and compareinstances
// ---------------------------------------------------------------------------

static INSTANCE_CACHE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static CLONE_CACHE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

fn first_cell(lua_state: usize, count: Result<usize, usize>) -> Option<Cell> {
    match count {
        Ok(count) if count >= 1 => support::result_cell(lua_state, 0),
        _ => None,
    }
}

fn lookup_cached_instance(candidate: usize, instance: &Cell) -> Option<Cell> {
    if !support::is_table_object(candidate) { return None; }
    let mut found = None;
    let mut visited = 0usize;
    let _ = scan::each_entry(candidate, |key, value| {
        visited += 1;
        if visited > CACHE_SCAN_ENTRY_LIMIT { return false; }
        if scan::type_name(key) == "userdata" && scan::raw_equal(value, instance) {
            found = Some(*key);
            return false;
        }
        true
    });
    found
}

fn cache_entry(lua_state: usize, instance: &Cell, known_only: bool) -> Option<(Cell, Cell)> {
    let registry_key_function =
        support::global_function(lua_state, "__synapse_instance_cache_registry_key");
    let instance_key_function =
        support::global_function(lua_state, "__synapse_instance_cache_instance_key");
    if let (Some(registry_key_function), Some(instance_key_function)) =
        (registry_key_function, instance_key_function) {
        let mut cache = INSTANCE_CACHE.load(std::sync::atomic::Ordering::Acquire);
        if cache == 0 {
            let registry = first_cell(lua_state, scan::call_global(lua_state, "getreg", &[]))?;
            if scan::cell_tag(&registry) != TAG_TABLE { return None; }
            let registry_table = scan::cell_address(&registry);
            let registry_key = first_cell(lua_state,
                support::call_lua(lua_state, registry_key_function, &[]))?;
            if scan::type_name(&registry_key) != "userdata" { return None; }
            let candidate = scan::raw_get(registry_table, &registry_key)?;
            if scan::cell_tag(&candidate) != TAG_TABLE { return None; }
            cache = scan::cell_address(&candidate);
            INSTANCE_CACHE.store(cache, std::sync::atomic::Ordering::Release);
        }
        let key = first_cell(lua_state,
            support::call_lua(lua_state, instance_key_function, &[*instance]))?;
        if scan::type_name(&key) != "userdata" { return None; }
        return Some((support::table_cell(cache), key));
    }
    let cache = INSTANCE_CACHE.load(std::sync::atomic::Ordering::Acquire);
    if cache != 0 {
        if let Some(key) = lookup_cached_instance(cache, instance) {
            return Some((support::table_cell(cache), key));
        }
        if known_only { return None; }
    }
    let registry = first_cell(lua_state, scan::call_global(lua_state, "getreg", &[]))?;
    if scan::cell_tag(&registry) != TAG_TABLE { return None; }
    let registry_table = scan::cell_address(&registry);
    let mut found = None;
    let mut visited = 0usize;
    let _ = scan::each_entry(registry_table, |_, candidate| {
        visited += 1;
        if visited > CACHE_SCAN_REGISTRY_LIMIT { return false; }
        if scan::cell_tag(candidate) != TAG_TABLE { return true; }
        let candidate = scan::cell_address(candidate);
        if let Some(key) = lookup_cached_instance(candidate, instance) {
            INSTANCE_CACHE.store(candidate, std::sync::atomic::Ordering::Release);
            found = Some((support::table_cell(candidate), key));
            return false;
        }
        true
    });
    found
}

fn cloneref_cache_entry(lua_state: usize, instance: &Cell) -> Option<(Cell, Cell)> {
    let clone_cache = CLONE_CACHE.load(std::sync::atomic::Ordering::Acquire);
    if clone_cache != 0 {
        if let Some(known) = scan::raw_get(clone_cache, instance)
            .filter(|cell| scan::cell_tag(cell) == TAG_TABLE) {
            let known_table = scan::cell_address(&known);
            let entries = scan::raw_get(known_table, &support::number_cell(1.0));
            let key = scan::raw_get(known_table, &support::number_cell(2.0));
            if let (Some(entries), Some(key)) = (entries, key) {
                if entries_table_has(&entries, &key) {
                    return Some((entries, key));
                }
            }
        }
    }
    if let Some(entry) = cache_entry(lua_state, instance, true) { return Some(entry); }
    let cache = INSTANCE_CACHE.load(std::sync::atomic::Ordering::Acquire);
    if cache == 0 { return None; }
    let compare = support::global_function(lua_state, "__synapse_compareinstances_raw")?;
    let mut found = None;
    let mut visited = 0usize;
    let _ = scan::each_entry(cache, |candidate_key, value| {
        visited += 1;
        if visited > CACHE_SCAN_ENTRY_LIMIT { return false; }
        if scan::type_name(candidate_key) != "userdata" || !is_instance(value) {
            return true;
        }
        if scan::pcall_function(lua_state, compare, &[*value, *instance])
            .is_some_and(|results| results.first().is_some_and(scan::truthy)
                && results.get(1).is_some_and(scan::truthy)) {
            found = Some((support::table_cell(cache), *candidate_key));
            return false;
        }
        true
    });
    found
}

fn entries_table_has(entries: &Cell, key: &Cell) -> bool {
    if scan::cell_tag(entries) != TAG_TABLE { return false; }
    scan::raw_get(scan::cell_address(entries), key).is_some()
}

/// Collects the keys of cache entries that alias `instance`, either by raw
/// identity or through the instance comparator.
fn alias_keys(entries: &[(Cell, Cell)], instance: &Cell,
    mut same_instance: impl FnMut(&Cell) -> Option<bool>) -> Vec<Cell> {
    let mut aliases = Vec::new();
    for (key, value) in entries {
        if scan::raw_equal(value, instance) || same_instance(value) == Some(true) {
            aliases.push(*key);
        }
    }
    aliases
}

fn invalidate_cache_entries(lua_state: usize, entries: Option<Cell>, key: Option<Cell>,
    instance: &Cell) {
    let Some(entries) = entries else { return; };
    if let Some(key) = key {
        let _ = support::set_table_value(lua_state, &entries, &key, &support::nil_cell());
    }
    let compare = support::global_function(lua_state, "__synapse_compareinstances_raw");
    let mut collected: Vec<(Cell, Cell)> = Vec::new();
    let mut visited = 0usize;
    let _ = scan::each_entry(scan::cell_address(&entries), |candidate_key, value| {
        visited += 1;
        if visited > CACHE_SCAN_ENTRY_LIMIT { return false; }
        collected.push((*candidate_key, *value));
        true
    });
    let aliases = alias_keys(&collected, instance, |value| {
        if !is_instance(value) { return None; }
        let compare = compare?;
        let results = scan::pcall_function(lua_state, compare, &[*value, *instance])?;
        let ok = results.first().is_some_and(scan::truthy);
        let same = results.get(1).is_some_and(scan::truthy);
        Some(ok && same)
    });
    for alias in aliases {
        let _ = support::set_table_value(lua_state, &entries, &alias, &support::nil_cell());
    }
}

unsafe extern "sysv64" fn cache_invalidate_native(lua_state: usize) -> i32 {
    let _fs = scan::FsRestore::new();
    let Some(instance) = support::argument_cell(lua_state, 1).filter(is_instance) else {
        return scan::error_result(lua_state, "cache.invalidate expects an Instance");
    };
    let entry = cache_entry(lua_state, &instance, false);
    invalidate_cache_entries(lua_state, entry.map(|entry| entry.0), entry.map(|entry| entry.1),
        &instance);
    0
}

unsafe extern "sysv64" fn cache_iscached_native(lua_state: usize) -> i32 {
    let _fs = scan::FsRestore::new();
    let Some(instance) = support::argument_cell(lua_state, 1).filter(is_instance) else {
        return scan::error_result(lua_state, "cache.iscached expects an Instance");
    };
    let cached = cache_entry(lua_state, &instance, false)
        .is_some_and(|(entries, key)| entries_table_has(&entries, &key));
    support::push_boolean(lua_state, cached)
}

unsafe extern "sysv64" fn cache_replace_native(lua_state: usize) -> i32 {
    let _fs = scan::FsRestore::new();
    let instance = support::argument_cell(lua_state, 1).unwrap_or_else(support::nil_cell);
    let replacement = support::argument_cell(lua_state, 2).unwrap_or_else(support::nil_cell);
    if !is_instance(&instance) || !is_instance(&replacement) {
        return scan::error_result(lua_state, "cache.replace expects two Instances");
    }
    if let Some((entries, key)) = cache_entry(lua_state, &instance, false) {
        let _ = support::set_table_value(lua_state, &entries, &key, &replacement);
    }
    0
}

unsafe extern "sysv64" fn compareinstances_native(lua_state: usize) -> i32 {
    let _fs = scan::FsRestore::new();
    let left = support::argument_cell(lua_state, 1).unwrap_or_else(support::nil_cell);
    let right = support::argument_cell(lua_state, 2).unwrap_or_else(support::nil_cell);
    if !is_instance(&left) || !is_instance(&right) {
        return scan::error_result(lua_state, "compareinstances expects two Instances");
    }
    let Some(compare) = support::global_function(lua_state, "__synapse_compareinstances_raw")
        else { return 0; };
    match support::call_lua(lua_state, compare, &[left, right]) {
        Ok(count) if count >= 1 => {
            let value = support::result_cell(lua_state, 0).is_some_and(|cell| scan::truthy(&cell));
            support::push_boolean(lua_state, value)
        }
        Ok(_) => support::push_boolean(lua_state, false),
        Err(address) => scan::finish(address),
    }
}

unsafe extern "sysv64" fn cloneref_native(lua_state: usize) -> i32 {
    let _fs = scan::FsRestore::new();
    let Some(instance) = support::argument_cell(lua_state, 1).filter(is_instance) else {
        return scan::error_result(lua_state, "cloneref expects an Instance");
    };
    let entry = cloneref_cache_entry(lua_state, &instance);
    let original = entry.and_then(|(entries, key)| scan::raw_get(scan::cell_address(&entries), &key)
        .map(|value| (value, entries, key)));
    if let Some((_, entries, key)) = original {
        let _ = support::set_table_value(lua_state, &entries, &key, &support::nil_cell());
    }
    let raw = support::global_function(lua_state, "__synapse_cloneref_raw");
    let Some(raw) = raw else { return 0; };
    let outcome = scan::pcall_function(lua_state, raw, &[instance]);
    if let Some((original, entries, key)) = original {
        let _ = support::set_table_value(lua_state, &entries, &key, &original);
    }
    let Some(results) = outcome else { return 0; };
    let ok = results.first().is_some_and(scan::truthy);
    let cloned = results.get(1).copied().unwrap_or_else(support::nil_cell);
    if !ok {
        let _ = support::push_cell(lua_state, &cloned);
        return support::ERROR_SENTINEL;
    }
    if !is_instance(&cloned) || scan::raw_equal(&cloned, &instance) {
        return scan::error_result(lua_state,
            "cloneref could not create a distinct Instance reference");
    }
    if let Some((entries, key)) = entry {
        let clone_cache = CLONE_CACHE.load(std::sync::atomic::Ordering::Acquire);
        if clone_cache != 0 {
            if let Some(record) = support::create_table(lua_state, 2, 0) {
                let record_cell = support::table_cell(record);
                let _ = support::set_table_value(lua_state, &record_cell,
                    &support::number_cell(1.0), &entries);
                let _ = support::set_table_value(lua_state, &record_cell,
                    &support::number_cell(2.0), &key);
                let _ = support::set_table_value(lua_state,
                    &support::table_cell(clone_cache), &cloned, &record_cell);
            }
        }
    }
    match done_cell(lua_state, &cloned) {
        Outcome::Done(count) => count,
        _ => 0,
    }
}

// ---------------------------------------------------------------------------
// getallthreads
// ---------------------------------------------------------------------------

struct AllThreadsJob {
    walker: ThreadWalker,
    threads: Vec<Cell>,
    seen: HashSet<usize>,
}

impl AllThreadsJob {
    fn advance(&mut self, lua_state: usize) -> Outcome {
        loop {
            match self.walker.poll(lua_state) {
                Ok(Poll::Wait) => return Outcome::Wait,
                Ok(Poll::Done) => return self.finish(lua_state),
                Ok(Poll::Candidate(thread)) => {
                    if self.seen.insert(scan::cell_address(&thread)) {
                        self.threads.push(thread);
                    }
                }
                Err(_) => return self.finish(lua_state),
            }
        }
    }

    fn finish(&mut self, lua_state: usize) -> Outcome {
        let running = support::global_table(lua_state, "coroutine")
            .and_then(|library| support::table_field_function(library, "running"))
            .and_then(|running| support::call_lua(lua_state, running, &[]).ok()
                .filter(|&count| count >= 1))
            .and_then(|_| support::result_cell(lua_state, 0));
        if let Some(running) = running {
            if self.seen.insert(scan::cell_address(&running)) {
                self.threads.push(running);
            }
        }
        match scan::build_sequence(lua_state, &self.threads) {
            Some(table) => done_cell(lua_state, &table),
            None => Outcome::Done(0),
        }
    }
}

unsafe extern "sysv64" fn getallthreads_native(lua_state: usize) -> i32 {
    let _fs = scan::FsRestore::new();
    scan::run(lua_state, AllThreadsJob {
        walker: ThreadWalker::new(lua_state),
        threads: Vec::new(),
        seen: HashSet::new(),
    })
}

// ---------------------------------------------------------------------------
// Registration
// ---------------------------------------------------------------------------

macro_rules! scan_jobs {
    ($($job:ty),* $(,)?) => {$(
        impl scan::ScanJob for $job {
            fn advance(&mut self, lua_state: usize) -> Outcome {
                <$job>::advance(self, lua_state)
            }
        }
    )*};
}

scan_jobs!(InstancesJob, ActorsJob, ScriptsJob, ModulesJob, LoadedModulesJob, ModuleEnvJob,
    FilterGcJob, ThreadJob, AllThreadsJob);

pub fn register() -> Result<(), String> {
    let snapshot = guest::exec::ready_snapshot()?;
    let lua_state = snapshot.lua_state;
    support::install(snapshot.image_base, lua_state)?;
    let mut page = guest::abi::ThunkPage::new().ok_or("scan thunk page is unavailable")?;
    let continuation = scan::install_continuation(&mut page)?;
    let error_target = crate::native::newcclosure::runtime_error_address();
    if error_target == 0 { return Err("scan error target is unavailable".into()); }
    let iterator_continuation = page.yieldable_continuation(
        modules_iter_continue as *const () as usize, error_target)
        .ok_or("module iterator continuation could not be emitted")?;
    ITER_CONTINUATION.store(iterator_continuation, std::sync::atomic::Ordering::Release);
    let mut callbacks = support::Callbacks::new()
        .ok_or("scan callback thunk is unavailable")?;
    ITERATOR_CALLBACK.store(callbacks.thunk(modules_iter_native)
        .ok_or("module iterator thunk could not be emitted")?,
        std::sync::atomic::Ordering::Release);
    META_CALLBACK.store(callbacks.thunk(modules_iter_meta_native)
        .ok_or("module iterator metamethod thunk could not be emitted")?,
        std::sync::atomic::Ordering::Release);
    let mut publish = |name: &str, raw: usize, continuation: usize| -> Result<(), String> {
        let thunk = callbacks.thunk(unsafe {
            std::mem::transmute::<usize, unsafe extern "sysv64" fn(usize) -> i32>(raw)
        })
            .ok_or_else(|| format!("thunk for {name} could not be emitted"))?;
        scan::publish_native(lua_state, name, thunk, continuation)
    };
    for (name, raw) in [
        ("filtergc", filtergc_native as *const () as usize),
        ("getscripts", getscripts_native as *const () as usize),
        ("getrunningscripts", getrunningscripts_native as *const () as usize),
        ("getscriptthread", getscriptthread_native as *const () as usize),
        ("getloadedmodules", getloadedmodules_native as *const () as usize),
        ("getmodules", getmodules_native as *const () as usize),
        ("getsenv", getsenv_native as *const () as usize),
        ("getmenv", getmenv_native as *const () as usize),
        ("getinstances", getinstances_native as *const () as usize),
        ("getnilinstances", getnilinstances_native as *const () as usize),
        ("getactors", getactors_native as *const () as usize),
        ("getallthreads", getallthreads_native as *const () as usize),
        ("cloneref", cloneref_native as *const () as usize),
        ("compareinstances", compareinstances_native as *const () as usize),
        ("__synx_cache_invalidate", cache_invalidate_native as *const () as usize),
        ("__synx_cache_iscached", cache_iscached_native as *const () as usize),
        ("__synx_cache_replace", cache_replace_native as *const () as usize),
    ] {
        publish(name, raw, continuation)?;
    }
    let clone_cache = support::create_weak_key_table(lua_state)
        .ok_or("instance clone cache could not be created")?;
    support::root(lua_state, &support::table_cell(clone_cache));
    CLONE_CACHE.store(clone_cache, std::sync::atomic::Ordering::Release);
    INSTANCE_CACHE.store(0, std::sync::atomic::Ordering::Release);
    Ok(())
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use guest::layout::TVALUE_STRIDE;

    fn userdata(address: u64) -> Cell {
        let mut cell = [0u8; TVALUE_STRIDE];
        cell[..8].copy_from_slice(&address.to_le_bytes());
        cell[12..16].copy_from_slice(&scan::TAG_USERDATA.to_le_bytes());
        cell
    }

    #[test]
    fn option_schemas_are_unique_per_kind() {
        for kind in [FilterKind::Table, FilterKind::Function, FilterKind::Thread,
            FilterKind::Userdata] {
            let schema = kind.schema();
            let mut names = HashSet::new();
            for (name, _) in schema {
                assert!(names.insert(*name), "duplicate option {name}");
            }
        }
        assert_eq!(FilterKind::from_cell(&userdata(1)), None);
        assert_eq!(FilterKind::from_cell(&support::number_cell(1.0)), None);
    }

    #[test]
    fn thread_candidates_are_visited_once_in_order() {
        let mut candidates = ThreadCandidates::default();
        assert_eq!(candidates.collect([10, 20, 10, 30, 20, 40]), vec![10, 20, 30, 40]);
        let mut candidates = ThreadCandidates::default();
        assert!(candidates.accept(10));
        assert!(!candidates.accept(10));
        assert!(candidates.accept(11));
    }

    #[test]
    fn cache_aliases_keep_raw_and_compared_matches() {
        let instance = userdata(0x1000);
        let entries = [
            (userdata(0x2000), userdata(0x1000)), // rawequal alias
            (userdata(0x2001), userdata(0x3000)), // comparator alias
            (userdata(0x2002), userdata(0x4000)), // unrelated
        ];
        let aliases = alias_keys(&entries, &instance, |value| {
            Some(scan::cell_address(value) == 0x3000)
        });
        assert_eq!(aliases, vec![userdata(0x2000), userdata(0x2001)]);
    }

    #[test]
    fn cache_aliases_ignore_non_instances() {
        let instance = userdata(0x1000);
        let entries = [(userdata(0x2000), support::number_cell(1.0))];
        let aliases = alias_keys(&entries, &instance, |_| None);
        assert!(aliases.is_empty());
    }
}

/// Script and thread introspection forwards.
///
/// Startup stage `script_api`; the shared prelude state is in scope.
pub(crate) const PRELUDE_API_SOURCE: &str = r#"publish("getscripts", function(...) return synx.native("getscripts", ...) end)

publish("getrunningscripts", function(...) return synx.native("getrunningscripts", ...) end)

publish("getscriptthread", function(...) return synx.native("getscriptthread", ...) end)

publish("getloadedmodules", function(...) return synx.native("getloadedmodules", ...) end)

publish("getmodules", function(...) return synx.native("getmodules", ...) end)

publish("getscriptbytecode", function(script)
    return synx.native("getscriptbytecode", script)
end)

publish("getscriptclosure", function(script)
    return synx.native("getscriptclosure", script)
end)

publish("getscripthash", function(script)
    return synx.native("getscripthash", script)
end)

publish("getsenv", function(...) return synx.native("getsenv", ...) end)

publish("getmenv", function(...) return synx.native("getmenv", ...) end)

publish("getcallingscript", function()


    local provider = rawget(genv, "__synx_getscriptfromthread_raw")
    assert(type(provider) == "function", "thread script provider is unavailable")
    local script, reason = provider()
    if reason ~= nil then error(reason, 2) end
    return script
end)

publish("getscriptfromthread", function(thread)
    assert(type(thread) == "thread", "getscriptfromthread expects a thread")
    local provider = rawget(genv, "__synx_getscriptfromthread_raw")
    assert(type(provider) == "function", "thread script provider is unavailable")
    local script, reason = provider(thread)
    if reason ~= nil then error(reason, 2) end
    return script
end)"#;
