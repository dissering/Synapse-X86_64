// The `syn` namespace blocks installed by the executor environment.
//
// Both blocks are kept as source because they are wiring, not algorithms:
// they publish the *existing* tables and function objects under their public
// names, and the exported identities (syn.crypt is crypt, syn.cache_replace
// forwards to cache.replace, syn is the same table before and after the proto
// block) are the contract. Re-creating those objects as native closures would
// change the identities the API promises, so the Rust crate owns the source
// and runs it at the same point in the environment sequence instead.

/// Runs after the prelude chunk. The prelude's locals are not visible to a
/// separate chunk, so the three names it needs are re-read from the global
/// environment; mark_forwarder is the same weak-table bookkeeping.
pub(crate) const PRELUDE_SOURCE: &str = r#"
local genv = getgenv()
local synx = rawget(genv, "synx")
local forwarders = type(synx) == "table" and rawget(synx, "_forwarders") or nil
if type(forwarders) ~= "table" then forwarders = setmetatable({}, { __mode = "k" }) end
local function mark_forwarder(callback)
    forwarders[callback] = true
    return callback
end
local syn_namespace = type(rawget(genv, "syn")) == "table" and rawget(genv, "syn") or {}
syn_namespace.cache_replace = mark_forwarder(function(instance, replacement)
    return cache.replace(instance, replacement)
end)
syn_namespace.cache_invalidate = mark_forwarder(function(instance)
    return cache.invalidate(instance)
end)
syn_namespace.is_cached = mark_forwarder(function(instance)
    return cache.iscached(instance)
end)
syn_namespace.set_thread_identity = mark_forwarder(function(identity)
    return setthreadidentity(identity)
end)
syn_namespace.get_thread_identity = mark_forwarder(function()
    return getthreadidentity()
end)
syn_namespace.write_clipboard = mark_forwarder(function(content)
    return setclipboard(content)
end)
syn_namespace.queue_on_teleport = mark_forwarder(function(source)
    return queue_on_teleport(source)
end)
syn_namespace.clear_teleport_queue = mark_forwarder(function()
    return clearqueueonteleport()
end)
syn_namespace.request = mark_forwarder(function(options)
    return request(options)
end)
syn_namespace.is_beta = mark_forwarder(function()
    return false
end)
syn_namespace.crypt = crypt
syn_namespace.crypto = crypt
-- Merge the synx helper surface into syn. Existing syn entries win on a
-- collision; synx stays as the compatibility alias.
if type(synx) == "table" then
    for name, value in pairs(synx) do
        if type(value) == "function" and syn_namespace[name] == nil then
            syn_namespace[name] = value
        end
    end
end
rawset(genv, "syn", syn_namespace)
"#;

/// Runs at the point proto_hook.WRAPPER used to run: the native prepare
/// captures its dependencies first, then the block extends the existing syn
/// table in place. proto_hook_deps stays a local: the native prepare already
/// owns the same inputs, it is kept only so the block's shape is unchanged.
pub(crate) const PROTO_SOURCE: &str = r#"
__synx_proto_hook_prepare_raw()
local proto_hook_deps = {}

do
    local syn = rawget(getgenv(), "syn")
    assert(type(syn) == "table", "syn namespace is unavailable")
    local value_typeof = typeof
    local compare_instances = __synapse_compareinstances_raw
    local invoke_trampoline = trampolinecall
    local raw_getsenv = getsenv
    local raw_getmenv = getmenv
    local raw_getfenv = getfenv
    local secure_loadstring = loadstring
    local secure_setstackhidden = setstackhidden

    local SEAL_PREFIX = "SYNSEAL1:"
    local SEAL_MAX_SOURCE = 1024 * 1024
    local SEAL_MAX_TOKEN = 2 * 1024 * 1024
    local SEAL_KEY = "lfM2V79GafknpNcdmnFFEGbCwtIjbEi9G/gWiBn2jjM="
    local seal_encrypt, seal_decrypt = crypt.encrypt, crypt.decrypt
    local seal_hmac, seal_random = crypt.hmac, crypt.generatebytes

    local seal_equal = __synx_seal_equal_raw
    proto_hook_deps.seal_prefix = SEAL_PREFIX
    proto_hook_deps.seal_max_source = SEAL_MAX_SOURCE
    proto_hook_deps.seal_max_token = SEAL_MAX_TOKEN
    proto_hook_deps.seal_key = SEAL_KEY
    proto_hook_deps.seal_encrypt = seal_encrypt
    proto_hook_deps.seal_decrypt = seal_decrypt
    proto_hook_deps.seal_hmac = seal_hmac
    proto_hook_deps.seal_random = seal_random
    proto_hook_deps.secure_loadstring = secure_loadstring
    proto_hook_deps.secure_setstackhidden = secure_setstackhidden

    local create_secure_function = __synx_create_secure_function_raw
    local open_secure_function = __synx_open_secure_function_raw
    local compile_secure_source = __synx_compile_secure_source_raw
    local run_secure_function = __synx_run_secure_function_raw
    local secrun = __synx_secrun_raw

    local protect_gui = __synx_protect_gui_raw
    local unprotect_gui = __synx_unprotect_gui_raw

    local script_environment_for = __synx_script_environment_for_raw
    local script_line_limit = __synx_script_line_limit_raw

    local secure_call = __synx_secure_call_raw

    syn.secure_call = secure_call
    syn.protect_gui = protect_gui
    syn.unprotect_gui = unprotect_gui
    syn.create_secure_function = create_secure_function
    syn.run_secure_function = run_secure_function
    syn.secrun = secrun
    syn.run_secure_lua = run_secure_function
    syn.trampoline_call = invoke_trampoline
    syn.trampolinecall = invoke_trampoline
    syn.run_on_actor = function(...) return runonactor(...) end
    syn.create_comm_channel = function(...) return createcommchannel(...) end
    syn.get_comm_channel = function(...) return getcommchannel(...) end
    rawset(getgenv(), "syn", syn)
end
"#;

fn run_source(source: &str, chunk: &str) -> Result<(), String> {
    let bytecode = crate::scripts::luau::compile(source)?;
    crate::run_chunk(&bytecode, chunk)?;
    Ok(())
}

/// Installs the prelude `syn` namespace right after the prelude chunk.
pub fn install_prelude() -> Result<(), String> {
    run_source(PRELUDE_SOURCE, "synx_syn_namespace")
}

/// Installs the proto-hook `syn` members where proto_hook.WRAPPER used to.
pub fn install_proto() -> Result<(), String> {
    run_source(PROTO_SOURCE, "synx_proto_syn_namespace")
}

/// The `synx` helper surface: NATIVES roster and the native resolver.
///
/// Startup stage `synx_surface`; the shared prelude state is in scope.
pub(crate) const PRELUDE_SURFACE_SOURCE: &str = r#"synx.NATIVES = {
    "getgc", "getreg", "filtergc",
    "checkcaller", "iscclosure", "islclosure", "isexecutorclosure",
    "clonefunction", "newcclosure", "hookfunction", "restorefunction",
    "hookmetamethod", "getrawmetatable", "setrawmetatable",
    "isreadonly", "setreadonly", "getnamecallmethod", "getfunctionhash",
    "loadstring", "getscriptbytecode", "getscriptclosure", "getscripts",
    "getrunningscripts", "getloadedmodules", "getsenv", "getmenv", "getscripthash",
    "getcallingscript", "getscriptfromthread",
    "getconnections", "firesignal", "replicatesignal",
    "fireclickdetector", "firetouchinterest", "fireproximityprompt",
    "getcallbackvalue", "gethui", "getinstances", "getnilinstances",
    "cloneref", "compareinstances",
    "gethiddenproperty", "sethiddenproperty", "isscriptable", "setscriptable",
    "getthreadidentity", "setthreadidentity",
    "readfile", "writefile", "appendfile", "isfile", "isfolder", "getfilesize",
    "makefolder", "delfile", "delfolder", "listfiles", "loadfile",
    "renamefile", "movefile",
    "getcustomasset",
    "base64encode", "base64decode", "lz4compress", "lz4decompress",
    "request", "gethwid", "getfps", "setclipboard", "getclipboard",
    "queue_on_teleport", "getrenderproperty", "setrenderproperty",
    "isrenderobj", "cleardrawcache", "drawing_new", "setfflag", "getfflag",
    "saveinstance", "decompile", "getupvalue", "setupvalue", "getupvalues",
    "getconstants", "getconstant", "setconstant", "getproto", "getprotos",
    "getstack", "setstack", "getinfo",
}



local natives = {}
local provided = rawget(genv, "__synx_natives")
if type(provided) == "table" then
    for name, callback in next, provided do
        if type(callback) == "function" then natives[name] = callback end
    end
end
local debug_names = {
    getupvalue = true, setupvalue = true, getupvalues = true,
    getconstants = true, getconstant = true, setconstant = true,
    getproto = true, getprotos = true, getstack = true, setstack = true, getinfo = true,
}
local function registered_global(name)
    if debug_names[name] then
        local library = rawget(genv, "debug")
        if type(library) == "table" then
            local callback = rawget(library, name)
            if type(callback) == "function" and not forwarders[callback] then return callback end
        end
    elseif name == "drawing_new" then
        local library = rawget(genv, "Drawing")
        if type(library) == "table" then return rawget(library, "new") end
    end
    return rawget(genv, name)
end


local captured = {}
local previous_captured = type(previous) == "table" and rawget(previous, "_captured") or nil
if type(previous_captured) == "table" then
    for name, callback in next, previous_captured do
        if type(callback) == "function" and not forwarders[callback] then captured[name] = callback end
    end
end
synx._captured = captured
for _, name in ipairs(synx.NATIVES) do
    local callback = registered_global(name)
    if type(callback) == "function" and not forwarders[callback] then captured[name] = callback end
end
local function resolve_native(name)
    local callback = rawget(natives, name)
    if type(callback) == "function" and not forwarders[callback] then return callback end
    callback = registered_global(name)
    if type(callback) == "function" and not forwarders[callback] then
        captured[name] = callback
        return callback
    end
    callback = captured[name]
    if type(callback) == "function" and not forwarders[callback] then return callback end
    return nil
end
setmetatable(natives, { __index = function(_, name) return resolve_native(name) end })


function synx.native(name, ...)
    assert(type(name) == "string", "native name must be a string")
    local function_ = resolve_native(name)
    if type(function_) == "function" then
        return function_(...)
    end
    error(("not supported by this executor: %s (native unavailable)"):format(name), 2)
end

function synx.has(name)
    return type(name) == "string" and resolve_native(name) ~= nil
end
mark_forwarder(synx.native)
mark_forwarder(synx.has)


rawset(genv, "synx", synx)
rawset(genv, "__synx_natives", natives)
rawset(genv, "__synx_environment_loaded", nil)

__prelude.resolve_native = resolve_native"#;

#[cfg(test)]
mod tests {
    use super::{PRELUDE_SOURCE, PROTO_SOURCE};

    #[test]
    fn prelude_source_reuses_and_republishes_the_existing_table() {
        assert!(PRELUDE_SOURCE.contains(
            r#"local syn_namespace = type(rawget(genv, "syn")) == "table" and rawget(genv, "syn") or {}"#));
        assert!(PRELUDE_SOURCE.contains(r#"rawset(genv, "syn", syn_namespace)"#));
        assert!(!PRELUDE_SOURCE.contains(r#"rawset(genv, "syn", {})"#));
        for member in ["cache_replace", "cache_invalidate", "is_cached", "set_thread_identity",
            "get_thread_identity", "write_clipboard", "queue_on_teleport",
            "clear_teleport_queue", "request", "is_beta", "crypt", "crypto"] {
            assert!(PRELUDE_SOURCE.contains(&format!("syn_namespace.{member} =")), "{member}");
        }
    }

    #[test]
    fn proto_source_keeps_the_existing_table_and_extends_it() {
        assert!(PROTO_SOURCE.contains(r#"local syn = rawget(getgenv(), "syn")"#));
        assert!(PROTO_SOURCE.contains(r#"rawset(getgenv(), "syn", syn)"#));
        for member in ["secure_call", "protect_gui", "unprotect_gui",
            "create_secure_function", "run_secure_function", "secrun",
            "run_secure_lua", "trampoline_call", "trampolinecall",
            "run_on_actor", "create_comm_channel", "get_comm_channel"] {
            assert!(PROTO_SOURCE.contains(&format!("syn.{member} =")), "{member}");
        }
    }

    #[test]
    fn both_blocks_compile() {
        crate::scripts::luau::compile(PRELUDE_SOURCE).expect("prelude syn block compiles");
        crate::scripts::luau::compile(PROTO_SOURCE).expect("proto syn block compiles");
    }
}
