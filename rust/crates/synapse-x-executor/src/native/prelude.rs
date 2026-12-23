//! The startup prelude, split into ordered stages.
//!
//! The prelude used to be one long Lua chunk. It is now a
//! sequence of small chunks, each owned by the native module whose surface it
//! publishes. Chunk locals do not cross a chunk boundary, so the values the
//! old chunk shared live in one table: the first stage publishes it at
//! `getgenv().__synx_prelude_state` and the last stage drops it again. The
//! table holds exactly the shared locals of the old chunk:
//!
//! - `genv`, `synx`, `forwarders` and `previous` (the `synx` tables are reused
//!   across environment generations),
//! - `mark_forwarder` and `publish` (one function object each, so callbacks
//!   are still marked in the same weak table),
//! - `resolve_native` and `executor_version`, filled in by the stages that
//!   define them.
//!
//! Every stage after the first runs with [`PROLOGUE`] prepended. The prologue
//! only reads the shared table, so the publication order, the stack levels
//! inside the published closures and every exported identity stay exactly as
//! they were in the single chunk.

use std::sync::OnceLock;

/// The four bootstrap chunks, in order. Environment stages 1 and 2 run two
/// each, in their original order.
pub(crate) const BOOTSTRAP_SOURCES: [&str; 4] = [
    r#"function identifyexecutor()
    return "Synapse X", "2.1.3b"
end"#,
    r#"function getexecutorname()
    return identifyexecutor()
end"#,
    r#"local executor_environment = _G
function getgenv()
    return executor_environment
end"#,
    r#"function getrenv()
    local acquire = rawget(getgenv(), "__synx_getrenv_raw")
    assert(type(acquire) == "function", "runtime environment provider is unavailable")
    local environment = acquire()
    assert(type(environment) == "table", "runtime environment is unavailable")
    return environment
end"#,
];

/// Prepended to every stage after the first. The shared table is read back
/// through `getgenv()` rather than `_G`: the first stage repoints the `_G`
/// field of the executor table at an empty table, while `getgenv()` keeps
/// returning the executor table itself.
pub(crate) const PROLOGUE: &str = r#"local __prelude = rawget(getgenv(), "__synx_prelude_state")
assert(type(__prelude) == "table", "prelude state is unavailable")
local genv, synx = __prelude.genv, __prelude.synx
local forwarders, previous = __prelude.forwarders, __prelude.previous
local publish, mark_forwarder = __prelude.publish, __prelude.mark_forwarder
"#;

/// One stage of the startup prelude.
pub(crate) struct Stage {
    pub(crate) name: &'static str,
    pub(crate) source: &'static str,
    /// The first stage publishes the shared table; the rest open it.
    pub(crate) stateful: bool,
}

/// First startup stage: builds `synx`, the publishing helpers and the shared
/// prelude table every later stage opens.
///
/// Startup stage `core`; it publishes the shared prelude state.
pub(crate) const STATE_SOURCE: &str = r#"local synx = {}


local genv = _G
assert(type(genv) == "table", "executor global table is unavailable")
if rawget(genv, "_G") == genv or rawget(genv, "_G") == nil then rawset(genv, "_G", {}) end
local previous = rawget(genv, "synx")
local forwarders = type(previous) == "table" and rawget(previous, "_forwarders") or nil
if type(forwarders) ~= "table" then forwarders = setmetatable({}, { __mode = "k" }) end
synx._forwarders = forwarders
local function mark_forwarder(callback)
    forwarders[callback] = true
    return callback
end
local function publish(name, callback)


    rawset(genv, name, mark_forwarder(callback))
end




publish("require", function(module, ...)
    local engine_require = getrenv().require
    local result = table.pack(pcall(engine_require, module, ...))
    if result[1] then return table.unpack(result, 2, result.n) end
    local reason = result[2]
    if type(reason) ~= "string" or not string.find(reason,
        "Cannot require a non-RobloxScript module from a RobloxScript", 1, true) then
        error(reason, 0)
    end
    local prior = getthreadidentity()
    if prior ~= 8 then error(reason, 0) end
    local changed, change_error = setthreadidentity(2)
    if not changed then error(change_error or reason, 0) end
    local retry = table.pack(pcall(engine_require, module, ...))
    local restored, restore_error = setthreadidentity(prior)
    if not restored then error(restore_error or "could not restore identity after require", 0) end
    if not retry[1] then error(retry[2], 0) end
    return table.unpack(retry, 2, retry.n)
end)

rawset(genv, "__synx_prelude_state", {
    genv = genv,
    synx = synx,
    forwarders = forwarders,
    previous = previous,
    mark_forwarder = mark_forwarder,
    publish = publish,
})"#;

/// getgenv/getrenv/gettenv/isexecutorthread forwards.
///
/// Startup stage `environment`; the shared prelude state is in scope.
pub(crate) const PRELUDE_ENVIRONMENT_SOURCE: &str = r#"publish("getgenv", function()
    return genv
end)

publish("getrenv", function()
    local acquire = rawget(genv, "__synx_getrenv_raw")
    assert(type(acquire) == "function", "runtime environment provider is unavailable")
    local environment = acquire()
    assert(type(environment) == "table", "runtime environment is unavailable")
    return environment
end)

-- env_native registers getfenv directly; a Lua wrapper would add a stack level
-- and make getfenv() observe the wrapper's environment instead of the caller's.

publish("gettenv", function(thread)
    if thread ~= nil and type(thread) ~= "thread" then
        error("gettenv expects a thread", 2)
    end
    local acquire = rawget(genv, "__synx_gettenv_raw")
    assert(type(acquire) == "function", "gettenv provider is unavailable")
    local environment, reason = acquire(thread)
    if type(environment) ~= "table" then
        error(reason or "gettenv thread environment is unavailable", 2)
    end
    return environment
end)

publish("isexecutorthread", function(thread)
    if type(thread) ~= "thread" then error("isexecutorthread expects a thread", 2) end
    return rawequal(gettenv(thread), getfenv(0))
end)"#;

/// Namecall method, function hash and loadstring forwards.
///
/// Startup stage `binding_api`; the shared prelude state is in scope.
pub(crate) const PRELUDE_BINDING_SOURCE: &str = r#"local resolve_native = __prelude.resolve_native

publish("getnamecallmethod", function()
    return synx.native("getnamecallmethod")
end)

publish("setnamecallmethod", function(method)
    assert(type(method) == "string", "setnamecallmethod expects a string")
    local provider = rawget(genv, "__synx_setnamecallmethod_raw")
    assert(type(provider) == "function", "namecall method setter is unavailable")
    assert(provider(method), "could not set the namecall method")
end)

publish("getfunctionhash", function(function_)
    return synx.native("getfunctionhash", function_)
end)

publish("loadstring", function(source, chunk_name)
    local provider = resolve_native("loadstring")
    if provider then return provider(source, chunk_name) end
    return nil, "loadstring native unavailable"
end)"#;

/// Instance enumeration and callback-value forwards.
///
/// Startup stage `instance_api`; the shared prelude state is in scope.
pub(crate) const PRELUDE_INSTANCE_SOURCE: &str = r#"publish("getinstances", function(...) return synx.native("getinstances", ...) end)

publish("getactors", function(...) return synx.native("getactors", ...) end)

publish("getnilinstances", function(...) return synx.native("getnilinstances", ...) end)

publish("getcallbackvalue", function(instance, property)
    if typeof(instance) == "Instance" and type(property) == "string" then


        local success, value = pcall(function()
            return instance[property]
        end)
        if success then
            return value
        end
    end
    return synx.native("getcallbackvalue", instance, property)
end)"#;

/// Instance identity, hidden property and core-script helpers.
///
/// Startup stage `object_api`; the shared prelude state is in scope.
pub(crate) const PRELUDE_OBJECT_SOURCE: &str = r#"publish("cloneref", function(...) return synx.native("cloneref", ...) end)

publish("compareinstances", function(...) return synx.native("compareinstances", ...) end)




publish("gethiddenproperty", function(instance, property)
    return synx.native("gethiddenproperty", instance, property)
end)

publish("sethiddenproperty", function(instance, property, value)
    return synx.native("sethiddenproperty", instance, property, value)
end)

publish("isscriptable", function(instance, property)
    return synx.native("isscriptable", instance, property)
end)

publish("setscriptable", function(instance, property, scriptable)
    return synx.native("setscriptable", instance, property, scriptable == true)
end)


publish("iscorescript", function(script)
    assert(typeof(script) == "Instance", "iscorescript expects an Instance")
    if not (script:IsA("ModuleScript") or script:IsA("LocalScript") or
            script:IsA("Script") or script:IsA("CoreScript")) then
        return false
    end
    local core_gui = game:GetService("CoreGui")
    local core_packages = game:GetService("CorePackages")
    if script:IsDescendantOf(core_packages) then
        return script.Parent ~= core_packages
    end
    if not script:IsDescendantOf(core_gui) then
        return false
    end
    return script.Parent ~= core_gui
end)"#;

/// Thin engine forwards: input, fflags, teleport queue, saveinstance, decompile.
///
/// Startup stage `engine_api`; the shared prelude state is in scope.
pub(crate) const PRELUDE_ENGINE_SOURCE: &str = r#"publish("isrbxactive", function()
    return game:GetService("UserInputService"):IsWindowFocused()
end)

isgameactive = isrbxactive

publish("setfflag", function(name, value)
    return synx.native("setfflag", name, value)
end)

publish("getfflag", function(name)
    return synx.native("getfflag", name)
end)

publish("getfflagtype", function(name)
    return __synx_fflag_type_raw(getfflag(name))
end)

publish("queue_on_teleport", function(source)
    return synx.native("queue_on_teleport", source)
end)

queueonteleport = queue_on_teleport

publish("clearqueueonteleport", function()
    return synx.native("clearqueueonteleport")
end)

clear_teleport_queue = clearqueueonteleport
clearteleportqueue = clearqueueonteleport

publish("saveinstance", function(path)
    return synx.native("saveinstance", path)
end)

publish("decompile", function(script)
    return synx.native("decompile", script)
end)"#;

/// Merges the `synx` function surface into the executor environment.
///
/// Startup stage `merge`; the shared prelude state is in scope.
pub(crate) const PRELUDE_MERGE_SOURCE: &str = r#"local EXECUTOR_VERSION = __prelude.executor_version

for name, value in pairs(synx) do
    if type(value) == "function" then
        genv[name] = value
    end
end



genv.identifyexecutor = identifyexecutor
genv.getexecutorname = getexecutorname
genv.getgenv = getgenv

getgenv().__synx_environment_loaded = EXECUTOR_VERSION"#;

/// Last startup stage: drops the shared table and returns `synx`.
///
/// Startup stage `finish`; the shared prelude state is in scope.
pub(crate) const PRELUDE_FINISH_SOURCE: &str = r#"rawset(genv, "__synx_prelude_state", nil)
do return synx end"#;

/// The prelude in publication order. Each stage runs as its own chunk, in
/// this order, inside environment stage 3.
pub(crate) const STAGES: &[Stage] = &[
    Stage { name: "core", source: STATE_SOURCE, stateful: false },
    Stage { name: "synx_surface", source: super::syn_namespace::PRELUDE_SURFACE_SOURCE, stateful: true },
    Stage { name: "executor_identity", source: super::identity::PRELUDE_IDENTITY_SOURCE, stateful: true },
    Stage { name: "environment", source: PRELUDE_ENVIRONMENT_SOURCE, stateful: true },
    Stage { name: "gc_api", source: super::gc::PRELUDE_API_SOURCE, stateful: true },
    Stage { name: "closure_api", source: super::closure::PRELUDE_API_SOURCE, stateful: true },
    Stage { name: "metatable_api", source: super::metatable::PRELUDE_API_SOURCE, stateful: true },
    Stage { name: "binding_api", source: PRELUDE_BINDING_SOURCE, stateful: true },
    Stage { name: "script_api", source: super::script_scan::PRELUDE_API_SOURCE, stateful: true },
    Stage { name: "signal_api", source: super::signal::PRELUDE_API_SOURCE, stateful: true },
    Stage { name: "gethui", source: super::hui::PRELUDE_API_SOURCE, stateful: true },
    Stage { name: "instance_api", source: PRELUDE_INSTANCE_SOURCE, stateful: true },
    Stage { name: "cache_api", source: super::cache::PRELUDE_API_SOURCE, stateful: true },
    Stage { name: "object_api", source: PRELUDE_OBJECT_SOURCE, stateful: true },
    Stage { name: "thread_identity", source: super::identity::PRELUDE_THREAD_IDENTITY_SOURCE, stateful: true },
    Stage { name: "filesystem_api", source: super::fs::PRELUDE_API_SOURCE, stateful: true },
    Stage { name: "base64_api", source: super::codec::PRELUDE_BASE64_SOURCE, stateful: true },
    Stage { name: "crypto_aliases", source: super::crypto::PRELUDE_ALIAS_SOURCE, stateful: true },
    Stage { name: "lz4_api", source: super::codec::PRELUDE_LZ4_SOURCE, stateful: true },
    Stage { name: "http_api", source: super::http::PRELUDE_API_SOURCE, stateful: true },
    Stage { name: "window_api", source: super::misc::PRELUDE_API_SOURCE, stateful: true },
    Stage { name: "drawing_api", source: super::drawing::PRELUDE_API_SOURCE, stateful: true },
    Stage { name: "engine_api", source: PRELUDE_ENGINE_SOURCE, stateful: true },
    Stage { name: "comm_channels", source: super::misc::PRELUDE_COMM_SOURCE, stateful: true },
    Stage { name: "extensions_api", source: super::extensions::PRELUDE_API_SOURCE, stateful: true },
    Stage { name: "merge", source: PRELUDE_MERGE_SOURCE, stateful: true },
    Stage { name: "properties_api", source: super::reflection::PRELUDE_PROPERTIES_SOURCE, stateful: true },
    Stage { name: "references_api", source: super::reflection::PRELUDE_REFERENCES_SOURCE, stateful: true },
    Stage { name: "getobjects_api", source: super::asset::PRELUDE_API_SOURCE, stateful: true },
    Stage { name: "finish", source: PRELUDE_FINISH_SOURCE, stateful: true },
];

type CompiledStage = (&'static str, Vec<u8>);
type StageBytecode = Vec<CompiledStage>;

static STAGE_BYTECODE: OnceLock<Result<StageBytecode, String>> = OnceLock::new();
static BOOTSTRAP_BYTECODE: OnceLock<Result<Vec<Vec<u8>>, String>> = OnceLock::new();

fn stage_bytecode() -> Result<&'static [CompiledStage], String> {
    match STAGE_BYTECODE.get_or_init(|| {
        STAGES.iter().map(|stage| {
            let source = if stage.stateful {
                format!("{PROLOGUE}{}", stage.source)
            } else {
                stage.source.to_string()
            };
            crate::scripts::luau::compile(&source)
                .map(|bytecode| (stage.name, bytecode))
                .map_err(|error| format!("{}: {error}", stage.name))
        }).collect()
    }) {
        Ok(stages) => Ok(stages.as_slice()),
        Err(error) => Err(error.clone()),
    }
}

pub(crate) fn bootstrap_bytecode() -> Result<&'static [Vec<u8>], String> {
    match BOOTSTRAP_BYTECODE.get_or_init(|| {
        BOOTSTRAP_SOURCES.iter().map(|source| crate::scripts::luau::compile(source)).collect()
    }) {
        Ok(chunks) => Ok(chunks.as_slice()),
        Err(error) => Err(error.clone()),
    }
}

/// Compiles the bootstrap chunks and every startup stage off the VM thread.
pub(crate) fn prewarm() -> Result<(), String> {
    bootstrap_bytecode()?;
    stage_bytecode()?;
    Ok(())
}

/// Runs the startup stages in order. Stage 3 of the environment calls this.
pub(crate) fn install() -> Result<(), String> {
    for (name, bytecode) in stage_bytecode()? {
        crate::run_chunk(bytecode, &format!("synx_environment_{name}"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn stages_are_ordered_unique_and_stateful_after_the_first() {
        assert!(!STAGES.is_empty());
        assert!(!STAGES[0].stateful, "the first stage publishes the shared table");
        let mut names = HashSet::new();
        for (index, stage) in STAGES.iter().enumerate() {
            assert!(names.insert(stage.name), "duplicate stage {}", stage.name);
            assert!(!stage.source.trim().is_empty(), "{} is empty", stage.name);
            if index > 0 {
                assert!(stage.stateful, "{} must open the shared table", stage.name);
            }
        }
        assert_eq!(STAGES.last().map(|stage| stage.source), Some(PRELUDE_FINISH_SOURCE));
    }

    #[test]
    fn every_stage_compiles() {
        let stages = stage_bytecode().expect("startup stages compile");
        assert_eq!(stages.len(), STAGES.len());
    }

    #[test]
    fn bootstrap_chunks_compile_in_order() {
        let chunks = bootstrap_bytecode().expect("bootstrap chunks compile");
        assert_eq!(chunks.len(), BOOTSTRAP_SOURCES.len());
    }

    #[test]
    fn shared_state_is_published_and_dropped() {
        assert!(STATE_SOURCE.contains(r#"rawset(genv, "__synx_prelude_state", {"#));
        assert!(PRELUDE_FINISH_SOURCE.contains(r#"rawset(genv, "__synx_prelude_state", nil)"#));
        assert!(PROLOGUE.contains(r#"rawget(getgenv(), "__synx_prelude_state")"#));
    }

    #[test]
    fn every_prologue_field_has_a_publisher() {
        for (at, _) in PROLOGUE.match_indices("__prelude.") {
            let field: String = PROLOGUE[at + "__prelude.".len()..]
                .chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
            let published = STATE_SOURCE.contains(&format!("{field} ="))
                || STAGES.iter().any(|stage| stage.source.contains(&format!("__prelude.{field} =")));
            assert!(published, "prologue field {field} is never published");
        }
    }

    #[test]
    fn only_the_first_stage_binds_the_shared_names() {
        for stage in &STAGES[1..] {
            for name in ["genv", "synx", "publish", "mark_forwarder", "forwarders", "previous"] {
                assert!(!stage.source.contains(&format!("local {name} =")),
                    "{} shadows the shared {name}", stage.name);
                assert!(!stage.source.contains(&format!("local function {name}")),
                    "{} shadows the shared {name}", stage.name);
            }
        }
    }
}
