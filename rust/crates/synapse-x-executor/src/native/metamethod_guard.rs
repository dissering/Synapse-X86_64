use std::arch::{asm, global_asm};
use std::collections::HashSet;
use std::ffi::c_char;
use std::sync::{Mutex, OnceLock};

use guest::layout::{
    LS_BASE, LS_NAMECALL, LS_TOP, TAG_FUNCTION, TAG_NUMBER, TAG_STRING, TSTRING_DATA,
    TSTRING_LEN, TVALUE_STRIDE,
};
use guest::memory::{
    plausible_ptr, read_ptr, read_raw, read_u32, read_u64, read_u8, write_ptr, write_raw,
};

const PUSH_CCLOSURE_RVA: usize = 0x236_554f;
const SET_FIELD_RVA: usize = 0x236_4694;
const LUA_GLOBALSINDEX: i32 = -10002;
const C_UPREFS_OFFSET: usize = 0x30;
const CLOSURE_IS_C: usize = 3;
const MAX_ARGUMENTS: usize = 1024;
const MAX_KEY_BYTES: usize = 4096;
const MAX_SPECIALS_BYTES: usize = 64 * 1024;
const MODE_INDEX: usize = 0;
const MODE_NEWINDEX: usize = 1;
const MODE_NAMECALL: usize = 2;

struct FsRestore(usize);
impl FsRestore {
    fn new() -> Self {
        let mut base = 0;
        unsafe { asm!("rdfsbase {}", out(reg) base, options(nostack, preserves_flags)); }
        if base == 0 { base = elixir_win::guard::expected_guest_fs(); }
        Self(base)
    }
}
impl Drop for FsRestore {
    fn drop(&mut self) {
        unsafe { asm!("wrfsbase {}", in(reg) self.0, options(nostack, preserves_flags)); }
    }
}

fn special_sets() -> &'static Mutex<[HashSet<Vec<u8>>; 3]> {
    static SETS: OnceLock<Mutex<[HashSet<Vec<u8>>; 3]>> = OnceLock::new();
    SETS.get_or_init(|| Mutex::new([
        HashSet::new(), HashSet::new(), HashSet::new(),
    ]))
}

global_asm!(
    ".globl synapse_metamethod_guard_forward",
    "synapse_metamethod_guard_forward:",
    "push r12",
    "mov r12, rdi",
    "call {inner}",
    "mov rdi, r12",
    "pop r12",
    "cmp rax, -1",
    "je 3f",
    "cmp rax, {max_results}",
    "jbe 2f",
    "jmp rax",
    "2:",
    "ret",
    "3:",
    "mov rax, -1",
    "ret",
    inner = sym guard_forward_inner,
    max_results = const MAX_ARGUMENTS,
);

unsafe extern "sysv64" {
    fn synapse_metamethod_guard_forward(lua_state: usize) -> i32;
}

fn string_cell_bytes(cell: usize, limit: usize) -> Option<Vec<u8>> {
    if read_u32(cell + 12)? != TAG_STRING { return None; }
    let text = read_ptr(cell).filter(|&p| plausible_ptr(p))?;
    if read_u8(text + 1)? != TAG_STRING as u8 { return None; }
    let length = read_u32(text + TSTRING_LEN)? as usize;
    if length > limit { return None; }
    let mut bytes = vec![0u8; length];
    if length != 0 && !read_raw(text + TSTRING_DATA, &mut bytes) { return None; }
    Some(bytes)
}

fn method_bytes(lua_state: usize) -> Option<Vec<u8>> {
    let text = read_ptr(lua_state + LS_NAMECALL).filter(|&p| plausible_ptr(p))?;
    if read_u8(text + 1)? != TAG_STRING as u8 { return None; }
    let length = read_u32(text + TSTRING_LEN)? as usize;
    if length > MAX_KEY_BYTES { return None; }
    let mut bytes = vec![0u8; length];
    if length != 0 && !read_raw(text + TSTRING_DATA, &mut bytes) { return None; }
    Some(bytes)
}

fn upvalue_closure(closure: usize, index: usize) -> Option<usize> {
    let cell = closure.checked_add(C_UPREFS_OFFSET + index * TVALUE_STRIDE)?;
    if read_u32(cell + 12)? != TAG_FUNCTION { return None; }
    let function = read_ptr(cell).filter(|&p| plausible_ptr(p))?;
    (read_u8(function + 1)? == TAG_FUNCTION as u8).then_some(function)
}

unsafe extern "sysv64" fn guard_forward_inner(lua_state: usize) -> usize {
    let _fs = FsRestore::new();
    let Some(base) = read_ptr(lua_state + LS_BASE).filter(|&p| plausible_ptr(p)) else { return 0; };
    let Some(top) = read_ptr(lua_state + LS_TOP) else { return 0; };
    if top < base || (top - base) % TVALUE_STRIDE != 0 { return 0; }
    let arguments = (top - base) / TVALUE_STRIDE;
    if arguments > MAX_ARGUMENTS { return 0; }
    let Some(function_slot) = base.checked_sub(TVALUE_STRIDE) else { return 0; };
    let Some(closure) = read_ptr(function_slot).filter(|&p| plausible_ptr(p)) else { return 0; };
    if read_u8(closure + CLOSURE_IS_C) != Some(1) { return 0; }
    let Some(original) = upvalue_closure(closure, 0) else { return 0; };
    let Some(handler) = upvalue_closure(closure, 1) else { return 0; };
    let mode_cell = closure.checked_add(C_UPREFS_OFFSET + 2 * TVALUE_STRIDE);
    let mode = match mode_cell {
        Some(cell) if read_u32(cell + 12) == Some(TAG_NUMBER) =>
            read_u64(cell).map(f64::from_bits).unwrap_or(-1.0),
        _ => -1.0,
    };
    let mode_index = if mode == MODE_INDEX as f64 { MODE_INDEX }
        else if mode == MODE_NEWINDEX as f64 { MODE_NEWINDEX }
        else if mode == MODE_NAMECALL as f64 { MODE_NAMECALL }
        else { return 0; };

    let key = if mode_index == MODE_NAMECALL {
        method_bytes(lua_state)
    } else if arguments >= 2 {
        let key_cell = base.checked_add(TVALUE_STRIDE);
        key_cell.and_then(|cell| string_cell_bytes(cell, MAX_KEY_BYTES))
    } else {
        None
    };
    let special = match key {
        Some(bytes) => {
            let sets = special_sets().lock().unwrap_or_else(|poison| poison.into_inner());
            sets[mode_index].contains(bytes.as_slice())
        },
        None => false,
    };
    let target = if special { handler } else { original };
    crate::native::newcclosure::yieldable_call(lua_state, target)
}

unsafe extern "sysv64" fn metamethod_guard_new(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let Some(base) = read_ptr(lua_state + LS_BASE).filter(|&p| plausible_ptr(p)) else { return 0; };
    let Some(top) = read_ptr(lua_state + LS_TOP) else { return 0; };
    if top < base.saturating_add(4 * TVALUE_STRIDE) { return 0; }
    let Some(original) = upvalue_closure_from_cell(base, 0) else { return 0; };
    let Some(handler) = upvalue_closure_from_cell(base, 1) else { return 0; };
    let Some(specials) = string_cell_bytes(base.checked_add(2 * TVALUE_STRIDE).unwrap_or(0), MAX_SPECIALS_BYTES)
        else { return 0; };
    let mode_cell = base.checked_add(3 * TVALUE_STRIDE).unwrap_or(0);
    if read_u32(mode_cell + 12) != Some(TAG_NUMBER) { return 0; }
    let Some(mode_value) = read_u64(mode_cell).map(f64::from_bits) else { return 0; };
    let mode_index = if mode_value == MODE_INDEX as f64 { MODE_INDEX }
        else if mode_value == MODE_NEWINDEX as f64 { MODE_NEWINDEX }
        else if mode_value == MODE_NAMECALL as f64 { MODE_NAMECALL }
        else { return 0; };
    {
        let mut sets = special_sets().lock().unwrap_or_else(|poison| poison.into_inner());
        let set = &mut sets[mode_index];
        set.clear();
        for entry in specials.split(|&byte| byte == 0) {
            if entry.is_empty() || entry.len() > 256 { continue; }
            set.insert(entry.to_vec());
        }
        if set.is_empty() { return 0; }
    }
    let continuation = crate::native::newcclosure::yieldable_continuation();
    if continuation == 0 { return 0; }
    let image = guest::exec::ready_snapshot().map(|snapshot| snapshot.image_base).unwrap_or(0);
    if image == 0 { return 0; }
    let mut original_cell = [0u8; TVALUE_STRIDE];
    original_cell[..8].copy_from_slice(&original.to_le_bytes());
    original_cell[12..16].copy_from_slice(&TAG_FUNCTION.to_le_bytes());
    let mut handler_cell = [0u8; TVALUE_STRIDE];
    handler_cell[..8].copy_from_slice(&handler.to_le_bytes());
    handler_cell[12..16].copy_from_slice(&TAG_FUNCTION.to_le_bytes());
    let mut mode_cell = [0u8; TVALUE_STRIDE];
    mode_cell[..8].copy_from_slice(&(mode_index as f64).to_bits().to_le_bytes());
    mode_cell[12..16].copy_from_slice(&TAG_NUMBER.to_le_bytes());
    if !write_raw(base, &original_cell)
        || !write_raw(base.wrapping_add(TVALUE_STRIDE), &handler_cell)
        || !write_raw(base.wrapping_add(2 * TVALUE_STRIDE), &mode_cell)
        || !write_ptr(lua_state + LS_TOP, base.wrapping_add(3 * TVALUE_STRIDE)) {
        return 0;
    }
    let push: unsafe extern "sysv64" fn(
        usize,
        unsafe extern "sysv64" fn(usize) -> i32,
        *const c_char,
        i32,
        usize,
    ) = unsafe { std::mem::transmute(image + PUSH_CCLOSURE_RVA) };
    unsafe {
        push(
            lua_state,
            synapse_metamethod_guard_forward,
            core::ptr::null(),
            3,
            continuation,
        );
    }
    1
}

fn upvalue_closure_from_cell(base: usize, index: usize) -> Option<usize> {
    let cell = base.checked_add(index * TVALUE_STRIDE)?;
    if read_u32(cell + 12)? != TAG_FUNCTION { return None; }
    let function = read_ptr(cell).filter(|&p| plausible_ptr(p))?;
    (read_u8(function + 1)? == TAG_FUNCTION as u8).then_some(function)
}

pub fn register() -> Result<(), String> {
    let snapshot = guest::exec::ready_snapshot()?;
    guest::exec::with_guest_fs(|| unsafe {
        let push: unsafe extern "sysv64" fn(
            usize,
            unsafe extern "sysv64" fn(usize) -> i32,
            *const c_char,
            i32,
            usize,
        ) = std::mem::transmute(snapshot.image_base + PUSH_CCLOSURE_RVA);
        let set: unsafe extern "sysv64" fn(usize, i32, *const c_char) =
            std::mem::transmute(snapshot.image_base + SET_FIELD_RVA);
        push(
            snapshot.lua_state,
            metamethod_guard_new,
            c"__synx_metamethod_guard_raw".as_ptr(),
            0,
            0,
        );
        set(
            snapshot.lua_state,
            LUA_GLOBALSINDEX,
            c"__synx_metamethod_guard_raw".as_ptr(),
        );
    });
    Ok(())
}

/// The HttpGet/HttpPost and privileged-method guard.
/// Runs in environment stage 12.
pub(crate) const HTTPGET_GUARD_SOURCE: &str = r#"do

local data_model, send_request = game, request
local function http_get(self, url, no_cache)
    assert(self == data_model, "HttpGet expects the DataModel as its first argument")
    assert(type(url) == "string", "HttpGet expects a URL string")
    assert(no_cache == nil or type(no_cache) == "boolean", "HttpGet NoCache flag must be a boolean")
    -- Loaders (Luarmor among them) embed a per-request timestamp/token in the
    -- response and reject a saved or replayed copy as outdated. Always fetch a
    -- fresh body; the engine performs its own safe caching where appropriate.
    local response = send_request({ Url = url, Method = "GET" })
    assert(response.Success, "HttpGet failed: HTTP " .. tostring(response.StatusCode))
    return response.Body
end
local function http_post(self, url, data, content_type)
    assert(self == data_model, "HttpPost expects the DataModel as its first argument")
    assert(type(url) == "string", "HttpPost expects a URL string")
    assert(type(data) == "string", "HttpPost expects a body string")
    assert(content_type == nil or type(content_type) == "string",
        "HttpPost content type must be a string")
    local response = send_request({Url = url, Method = "POST", Body = data,
        Headers = {["Content-Type"] = content_type or "application/json"}})
    assert(response.Success, "HttpPost failed: HTTP " .. tostring(response.StatusCode))
    return response.Body
end
local function is_http_get(method)
    return method == "HttpGet" or method == "HttpGetAsync"
end
local function is_http_post(method)
    return method == "HttpPost" or method == "HttpPostAsync"
end

local denied_by_class = {
    MarketplaceService = {
        "PerformPurchase", "PerformPurchaseV2", "PerformBulkPurchase",
        "PerformSubscriptionPurchase", "PerformSubscriptionPurchaseV2",
        "PerformCancelSubscription", "PrepareCollectiblesPurchase",
        "PromptPurchase", "PromptProductPurchase", "PromptGamePassPurchase",
        "PromptBundlePurchase", "PromptBulkPurchase", "PromptPremiumPurchase",
        "PromptSubscriptionPurchase", "PromptCancelSubscription",
        "PromptRobloxSubscriptionPurchase", "PromptVIPServerPurchase",
        "PromptCollectiblesPurchase", "PromptNativePurchase",
        "PromptNativePurchaseWithContext", "PromptNativePurchaseWithLocalPlayer",
        "PromptNativePurchaseWithLocalPlayerWithPaymentSessionId",
        "PromptNativePurchaseWithPaymentSessionId", "PromptRobloxPurchase",
        "PromptThirdPartyPurchase", "GetRobuxBalance",
        "GetUserSubscriptionPaymentHistoryAsync",
        "GetUserSubscriptionDetailsInternalAsync",
    },
    HttpRbxApiService = {
        "GetAsyncFullUrl", "GetAsync", "PostAsync", "PostAsyncFullUrl",
        "RequestAsync",
    },
    HttpService = { "RequestInternal", "requestInternal" },
    OpenCloudService = { "HttpRequestAsync", "InvokeAsync", "GetApiV1" },
    ContentProvider = { "SetBaseUrl" },
    AccountService = {
        "GetCredentialsHeaders", "GetDeviceAccessToken",
        "GetDeviceIntegrityToken", "GetDeviceIntegrityTokenYield",
    },
    CaptureService = {
        "RetrieveCaptures", "GetCaptureUploadDataAsync", "CreatePostAsync",
        "DeleteCapture", "DeleteCapturesAsync",
    },
    LinkingService = { "OpenUrl" },
    MessageBusService = {
        "Call", "Publish", "MakeRequest", "PublishProtocolMethodRequest",
        "PublishProtocolMethodResponse", "Subscribe", "GetLast",
    },
    BrowserService = { "OpenBrowserWindow", "ExecuteJavaScript", "OpenNativeOverlay" },
    GuiService = { "OpenBrowserWindow", "OpenNativeOverlay" },
    ScriptContext = { "AddCoreScriptLocal" },
    AvatarEditorService = {
        "NoPromptApplyProfileConfiguration", "NoPromptCreateOutfit",
        "NoPromptDeleteOutfit", "NoPromptRenameOutfit", "NoPromptSaveAvatar",
        "NoPromptSaveAvatarThumbnailCustomization", "NoPromptSetFavorite",
        "NoPromptUpdateOutfit", "PerformCreateOutfitWithDescription",
        "PerformRenameOutfit", "PerformSaveAvatarWithDescription",
        "PerformUpdateOutfit", "SetAllowInventoryReadAccess",
        "PerformDeleteOutfit", "PerformSetFavorite",
    },
    Players = { "ReportAbuse", "ReportAbuseV3" },
}
local denied_by_method = {}
for class, methods in denied_by_class do
    for _, method in methods do
        local owners = denied_by_method[method]
        if owners == nil then owners = {}; denied_by_method[method] = owners end
        owners[class] = true
    end
end

local renderstep_bindings = {}
function getrendersteppedlist()
    local result = {}
    for _, entry in pairs(renderstep_bindings) do
        local bound_thread = entry.Thread
        if type(bound_thread) ~= "thread" then
            bound_thread = coroutine.create(entry.Guarded or entry.Function)
        end
        result[#result + 1] = {Name = entry.Name, Priority = entry.Priority,
            Function = entry.Function, Thread = bound_thread}
    end
    table.sort(result, function(a, b)
        if a.Priority == b.Priority then return a.Name < b.Name end
        return a.Priority < b.Priority
    end)
    return result
end

local instance_ok, instance_mt = pcall(getrawmetatable, data_model)
assert(instance_ok and type(instance_mt) == "table", "Instance metatable is unavailable")
local originals = rawget(getgenv(), "__synx_instance_metamethods")
if type(originals) ~= "table" then
    originals = {
        index = rawget(instance_mt, "__index"),
        namecall = rawget(instance_mt, "__namecall"),
        newindex = rawget(instance_mt, "__newindex"),
    }
    rawset(getgenv(), "__synx_instance_metamethods", originals)
end
local original_index = originals.index
if type(original_index) ~= "function" then original_index = rawget(instance_mt, "__index") end
local original_namecall = originals.namecall
if type(original_namecall) ~= "function" then original_namecall = rawget(instance_mt, "__namecall") end
assert(type(original_index) == "function" and type(original_namecall) == "function",
    "Instance metamethods are unavailable")

local function denied(self, method)
    local owners = denied_by_method[method]
    if owners == nil or not checkcaller() or typeof(self) ~= "Instance" then return false end
    return owners[original_index(self, "ClassName")] == true
end
local function blocked(self, method)
    error("blocked privileged service method: " .. original_index(self, "ClassName") .. "." .. method, 2)
end

local function index_guard(self, key)
    if self == data_model and is_http_get(key) then return http_get end
    if self == data_model and is_http_post(key) then return http_post end
    if denied(self, key) then blocked(self, key) end
    return original_index(self, key)
end

local function namecall_guard(self, ...)
    local method = getnamecallmethod()
    if self == data_model and is_http_get(method) then
        return http_get(self, ...)
    end
    if self == data_model and is_http_post(method) then
        return http_post(self, ...)
    end
    if typeof(self) ~= "Instance" then return original_namecall(self, ...) end
    if denied_by_method[method] ~= nil then
        if denied(self, method) then blocked(self, method) end
        return original_namecall(self, ...)
    end
    if method == "BindToRenderStep" or method == "UnbindFromRenderStep" then
        if denied(self, method) then blocked(self, method) end
        if original_index(self, "ClassName") == "RunService" then
            local arguments = table.pack(...)
            local name = arguments[1]
            local callback = nil
            if method == "BindToRenderStep" and type(arguments[2]) == "number"
                and type(arguments[3]) == "function" then
                callback = arguments[3]
                arguments[3] = function(...)
                    return xpcall(callback, __synx_report_callback_error, ...)
                end
            end
            local returns = table.pack(original_namecall(self, table.unpack(arguments, 1, arguments.n)))
            if type(name) == "string" then
                if callback ~= nil then
                    local bound_thread = coroutine.running()
                    if type(bound_thread) ~= "thread" then
                        bound_thread = coroutine.create(arguments[3])
                    end
                    renderstep_bindings[name] = {Name = name, Priority = arguments[2],
                        Function = callback, Guarded = arguments[3], Thread = bound_thread}
                elseif method == "UnbindFromRenderStep" then
                    renderstep_bindings[name] = nil
                end
            end
            return table.unpack(returns, 1, returns.n)
        end
    end
    return original_namecall(self, ...)
end

local guard_factory = rawget(getgenv(), "__synx_metamethod_guard_raw")
assert(type(guard_factory) == "function", "metamethod guard backend is unavailable")
local function guard_specials(extra)
    local seen, names = {}, {}
    local function add(name)
        if type(name) == "string" and name ~= "" and not seen[name] then
            seen[name] = true
            names[#names + 1] = name
        end
    end
    for _, name in ipairs(extra) do add(name) end
    for name in pairs(denied_by_method) do add(name) end
    table.sort(names)
    return table.concat(names, "\0")
end
local function install_guard(method_name, original, handler, specials, mode)
    assert(type(original) == "function", "Instance " .. method_name .. " metamethod is unavailable")
    local guard = guard_factory(original, handler, specials, mode)
    assert(type(guard) == "function", "could not create Instance " .. method_name .. " guard")
    local readonly = isreadonly(instance_mt)
    if readonly then setreadonly(instance_mt, false) end
    local ok, reason = pcall(rawset, instance_mt, method_name, guard)
    if readonly then setreadonly(instance_mt, true) end
    assert(ok, reason)
end
install_guard("__index", original_index, index_guard,
    guard_specials({"HttpGet", "HttpGetAsync", "HttpPost", "HttpPostAsync"}), 0)
install_guard("__namecall", original_namecall, namecall_guard,
    guard_specials({"HttpGet", "HttpGetAsync", "HttpPost", "HttpPostAsync",
        "BindToRenderStep", "UnbindFromRenderStep"}), 2)

end"#;
