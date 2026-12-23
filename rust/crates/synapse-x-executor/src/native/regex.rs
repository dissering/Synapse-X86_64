                                                                       
                                                                               

use std::{arch::asm, ffi::{c_char, CString}, sync::{atomic::{AtomicUsize,
    Ordering}, mpsc}, time::Duration};

use guest::{layout::{LS_BASE, LS_GLOBAL, LS_TOP, TAG_STRING, TSTRING_DATA,
    TSTRING_LEN, TVALUE_STRIDE}, memory::{plausible_ptr, read_ptr, read_u32,
    read_window, write_ptr, write_raw}};
use regex::bytes::{Captures, Regex, RegexBuilder};

const PUSH_CCLOSURE_RVA: usize = 0x236_554f;
const SET_FIELD_RVA: usize = 0x236_4694;
const PUSH_LSTRING_RVA: usize = 0x236_4f3d;
const LUA_GLOBALSINDEX: i32 = -10002;
const MAX_PATTERN: usize = 1024;
const MAX_TEXT: usize = 64 * 1024;
const MAX_REPLACEMENT: usize = 64 * 1024;
const MAX_CAPTURES: usize = 64;
const MAX_WAIT: Duration = Duration::from_secs(2);
const TAG_NIL: u32 = 0;
const TAG_BOOLEAN: u32 = 1;

static IMAGE_BASE: AtomicUsize = AtomicUsize::new(0);
static GLOBAL_STATE: AtomicUsize = AtomicUsize::new(0);

type Callback = unsafe extern "sysv64" fn(usize) -> i32;

struct FsRestore(usize);
impl FsRestore {
    fn new() -> Self {
        let mut base: usize;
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

fn compile_pattern(pattern: &[u8]) -> Result<Regex, String> {
    if pattern.len() > MAX_PATTERN { return Err("regex pattern is too long".into()); }
    let pattern = std::str::from_utf8(pattern)
        .map_err(|_| "regex pattern must be UTF-8".to_string())?;
    // The pure-Rust engine has no JIT; the size limits above bound the work.
    RegexBuilder::new(pattern).build()
        .map_err(|e| e.to_string())
}

fn search_regex(pattern: &[u8], text: &[u8]) -> Result<Option<Vec<Vec<u8>>>, String> {
    if pattern.len() > MAX_PATTERN || text.len() > MAX_TEXT {
        return Err("regex input is too long".into());
    }
    let re = compile_pattern(pattern)?;
    let Some(captures) = re.captures(text) else {
        return Ok(None);
    };
    if captures.len() > MAX_CAPTURES { return Err("regex has too many captures".into()); }
    Ok(Some((0..captures.len()).map(|index| captures.get(index)
        .map_or_else(Vec::new, |found| found.as_bytes().to_vec())).collect()))
}

fn append(output: &mut Vec<u8>, bytes: &[u8]) -> Result<(), String> {
    if output.len().checked_add(bytes.len()).is_none_or(|length| length > MAX_TEXT) {
        return Err("regex output is too long".into());
    }
    output.extend_from_slice(bytes);
    Ok(())
}

                                                                           
                                                                          
fn expand_replacement(output: &mut Vec<u8>, replacement: &[u8], text: &[u8],
    captures: &Captures<'_>) -> Result<(), String> {
    let whole = captures.get(0).expect("a regex capture has a whole match");
    let mut cursor = 0;
    while cursor < replacement.len() {
        if replacement[cursor] != b'$' || cursor + 1 == replacement.len() {
            append(output, &replacement[cursor..cursor + 1])?;
            cursor += 1;
            continue;
        }
        let next = replacement[cursor + 1];
        let expanded: Option<&[u8]> = match next {
            b'$' => Some(b"$"),
            b'&' => Some(whole.as_bytes()),
            b'`' => Some(&text[..whole.start()]),
            b'\'' => Some(&text[whole.end()..]),
            b'0'..=b'9' => {
                let mut digits = 1;
                let mut number = usize::from(next - b'0');
                if cursor + 2 < replacement.len() && replacement[cursor + 2].is_ascii_digit() {
                    number = number * 10 + usize::from(replacement[cursor + 2] - b'0');
                    digits = 2;
                }
                cursor += digits - 1;
                Some(captures.get(number).map_or(b"".as_slice(), |found| found.as_bytes()))
            }
            _ => None,
        };
        if let Some(bytes) = expanded { append(output, bytes)?; cursor += 2; }
        else { append(output, b"$")?; cursor += 1; }
    }
    Ok(())
}

fn replace_regex(pattern: &[u8], text: &[u8], replacement: &[u8]) -> Result<Vec<u8>, String> {
    if pattern.len() > MAX_PATTERN || text.len() > MAX_TEXT || replacement.len() > MAX_REPLACEMENT {
        return Err("regex input is too long".into());
    }
    let re = compile_pattern(pattern)?;
    let mut output = Vec::with_capacity(text.len());
    let mut previous = 0;
    for captures in re.captures_iter(text) {
        let whole = captures.get(0).expect("a regex capture has a whole match");
        append(&mut output, &text[previous..whole.start()])?;
        expand_replacement(&mut output, replacement, text, &captures)?;
        previous = whole.end();
    }
    append(&mut output, &text[previous..])?;
    Ok(output)
}

fn escape_regex(text: &[u8]) -> Vec<u8> {
    let mut escaped = Vec::with_capacity(text.len().saturating_mul(2));
    for &byte in text {
        if b".*+?^$()[]{}|\\".contains(&byte) { escaped.push(b'\\'); }
        escaped.push(byte);
    }
    escaped
}

                                                                           
                                                                           
                                                                               
fn run_worker<T, F>(operation: F) -> Result<T, String>
where T: Send + 'static, F: FnOnce() -> Result<T, String> + Send + 'static {
    let (sender, receiver) = mpsc::sync_channel(1);
    std::thread::Builder::new().name("synapse-regex".into()).spawn(move || {
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(operation))
            .unwrap_or_else(|_| Err("regex worker failed".into()));
        let _ = sender.send(result);
    }).map_err(|_| "regex worker thread could not be created".to_string())?;
    receiver.recv_timeout(MAX_WAIT).map_err(|error| match error {
        mpsc::RecvTimeoutError::Timeout => "regex operation timed out".to_string(),
        mpsc::RecvTimeoutError::Disconnected => "regex worker failed".to_string(),
    })?
}

fn arg_count(lua_state: usize) -> Option<usize> {
    let base = read_ptr(lua_state + LS_BASE).filter(|&p| plausible_ptr(p))?;
    let top = read_ptr(lua_state + LS_TOP)?;
    (top >= base && (top - base) % TVALUE_STRIDE == 0)
        .then_some((top - base) / TVALUE_STRIDE)
}

fn string_arg(lua_state: usize, index: usize, maximum: usize) -> Option<Vec<u8>> {
    if index == 0 || arg_count(lua_state)? < index { return None; }
    let base = read_ptr(lua_state + LS_BASE)?;
    let slot = base.checked_add((index - 1).checked_mul(TVALUE_STRIDE)?)?;
    if read_u32(slot + 12)? != TAG_STRING { return None; }
    let string = read_ptr(slot).filter(|&p| plausible_ptr(p))?;
    let length = read_u32(string + TSTRING_LEN)? as usize;
    if length > maximum { return None; }
    let bytes = read_window(string + TSTRING_DATA, length);
    (bytes.len() == length).then_some(bytes)
}

fn push_cell(lua_state: usize, value: u64, tag: u32) -> bool {
    let Some(top) = read_ptr(lua_state + LS_TOP).filter(|&p| plausible_ptr(p)) else { return false; };
    let mut cell = [0u8; TVALUE_STRIDE];
    cell[..8].copy_from_slice(&value.to_le_bytes());
    cell[12..16].copy_from_slice(&tag.to_le_bytes());
    write_raw(top, &cell) && write_ptr(lua_state + LS_TOP, top + TVALUE_STRIDE)
}

fn push_string(lua_state: usize, bytes: &[u8]) -> bool {
    let image = IMAGE_BASE.load(Ordering::Acquire);
    if image == 0 { return false; }
    let push: unsafe extern "sysv64" fn(usize, *const u8, usize) =
        unsafe { std::mem::transmute(image + PUSH_LSTRING_RVA) };
    guest::exec::with_guest_fs(|| unsafe { push(lua_state, bytes.as_ptr(), bytes.len()) });
    true
}

fn push_error(lua_state: usize, error: &str) -> i32 {
    if !push_cell(lua_state, 0, TAG_NIL) { return 0; }
    if push_string(lua_state, error.as_bytes()) { 2 } else { 1 }
}

fn valid_session(lua_state: usize) -> bool {
    let global = GLOBAL_STATE.load(Ordering::Acquire);
    global != 0 && read_ptr(lua_state + LS_GLOBAL) == Some(global)
}

unsafe extern "sysv64" fn validate_callback(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let outcome = std::panic::catch_unwind(|| {
        if !valid_session(lua_state) || arg_count(lua_state) != Some(1) {
            return Err("Regex.new expects a pattern".to_string());
        }
        let pattern = string_arg(lua_state, 1, MAX_PATTERN + 1)
            .ok_or_else(|| "Regex.new expects a pattern".to_string())?;
        run_worker(move || compile_pattern(&pattern).map(|_| ()))
    }).unwrap_or_else(|_| Err("regex validation failed".into()));
    if !push_cell(lua_state, u64::from(outcome.is_ok()), TAG_BOOLEAN) { return 0; }
    match outcome { Ok(()) => 1, Err(error) => if push_string(lua_state, error.as_bytes()) { 2 } else { 1 } }
}

unsafe extern "sysv64" fn match_callback(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let outcome = std::panic::catch_unwind(|| {
        if !valid_session(lua_state) || arg_count(lua_state) != Some(2) {
            return Err("Regex:Match expects two strings".to_string());
        }
        let pattern = string_arg(lua_state, 1, MAX_PATTERN + 1)
            .ok_or_else(|| "Regex:Match expects two strings".to_string())?;
        let text = string_arg(lua_state, 2, MAX_TEXT + 1)
            .ok_or_else(|| "Regex:Match expects two strings".to_string())?;
        run_worker(move || search_regex(&pattern, &text))
    }).unwrap_or_else(|_| Err("regex match failed".into()));
    match outcome {
        Err(error) => push_error(lua_state, &error),
        Ok(None) => if push_cell(lua_state, 0, TAG_BOOLEAN) { 1 } else { 0 },
        Ok(Some(captures)) => {
            if !push_cell(lua_state, 1, TAG_BOOLEAN) { return 0; }
            let mut count = 1;
            for capture in captures {
                if !push_string(lua_state, &capture) { return count; }
                count += 1;
            }
            count
        }
    }
}

unsafe extern "sysv64" fn replace_callback(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let outcome = std::panic::catch_unwind(|| {
        if !valid_session(lua_state) || arg_count(lua_state) != Some(3) {
            return Err("Regex:Replace expects three strings".to_string());
        }
        let pattern = string_arg(lua_state, 1, MAX_PATTERN + 1)
            .ok_or_else(|| "Regex:Replace expects three strings".to_string())?;
        let text = string_arg(lua_state, 2, MAX_TEXT + 1)
            .ok_or_else(|| "Regex:Replace expects three strings".to_string())?;
        let replacement = string_arg(lua_state, 3, MAX_REPLACEMENT + 1)
            .ok_or_else(|| "Regex:Replace expects three strings".to_string())?;
        run_worker(move || replace_regex(&pattern, &text, &replacement))
    }).unwrap_or_else(|_| Err("regex replacement failed".into()));
    match outcome { Ok(bytes) => if push_string(lua_state, &bytes) { 1 } else { 0 },
        Err(error) => push_error(lua_state, &error) }
}

unsafe extern "sysv64" fn escape_callback(lua_state: usize) -> i32 {
    let _fs = FsRestore::new();
    let outcome = std::panic::catch_unwind(|| {
        if !valid_session(lua_state) || arg_count(lua_state) != Some(1) {
            return Err("Regex.Escape expects text".to_string());
        }
        let text = string_arg(lua_state, 1, MAX_TEXT + 1)
            .ok_or_else(|| "Regex.Escape expects text".to_string())?;
        Ok(escape_regex(&text))
    }).unwrap_or_else(|_| Err("regex escape failed".into()));
    match outcome { Ok(bytes) => if push_string(lua_state, &bytes) { 1 } else { 0 },
        Err(error) => push_error(lua_state, &error) }
}

pub fn register() -> Result<(), String> {
    let snapshot = guest::exec::ready_snapshot()?;
    let global = read_ptr(snapshot.lua_state + LS_GLOBAL)
        .filter(|&p| plausible_ptr(p)).ok_or("Regex VM global is unavailable")?;
    IMAGE_BASE.store(snapshot.image_base, Ordering::Release);
    GLOBAL_STATE.store(global, Ordering::Release);
    let callbacks: &[(&str, Callback)] = &[
        ("__synapse_regex_validate_raw", validate_callback),
        ("__synapse_regex_match_raw", match_callback),
        ("__synapse_regex_replace_raw", replace_callback),
        ("__synapse_regex_escape_raw", escape_callback),
    ];
    guest::exec::with_guest_fs(|| unsafe {
        let push: unsafe extern "sysv64" fn(usize, Callback, *const c_char, i32, usize) =
            std::mem::transmute(snapshot.image_base + PUSH_CCLOSURE_RVA);
        let set: unsafe extern "sysv64" fn(usize, i32, *const c_char) =
            std::mem::transmute(snapshot.image_base + SET_FIELD_RVA);
        for (name, callback) in callbacks {
            let name = CString::new(*name).map_err(|error| error.to_string())?;
            push(snapshot.lua_state, *callback, name.as_ptr(), 0, 0);
            set(snapshot.lua_state, LUA_GLOBALSINDEX, name.as_ptr());
        }
        Ok(())
    })
}

            
           
                 

           
                                            
                                                                   
                                                            
                                                                   
                                                                                     
                                                                                     
                                                                                  
                                                                            
                                                    
                                                                                        
                                                                                
     

           
                                          
                                                                                 
                                                                                   
                                
                                         
                                                                                                
                                                   
                                                                        
                                                                        
                                                                                     
     
 

/// Former `-- @wrapper regex.WRAPPER` block, now owned by this module.
pub(crate) const WRAPPER_SOURCE: &str = r#"local raw_validate = __synapse_regex_validate_raw
local raw_match = __synapse_regex_match_raw
local raw_replace = __synapse_regex_replace_raw
local raw_escape = __synapse_regex_escape_raw

local Methods = {}
function Methods:Match(text)
    assert(type(text) == "string", "Regex:Match expects text")
    local results = table.pack(raw_match(self.Pattern, text))
    if results[1] == nil then error(results[2] or "Regex:Match failed", 2) end
    if results[1] == false then return nil end
    local captures = {}
    for index = 2, results.n do captures[index - 1] = results[index] end
    return {Captures = captures}
end
function Methods:Replace(text, replacement)
    assert(type(text) == "string" and type(replacement) == "string",
        "Regex:Replace expects text and replacement")
    local result, reason = raw_replace(self.Pattern, text, replacement)
    if result == nil then error(reason or "Regex:Replace failed", 2) end
    return result
end

Regex = {}
function Regex.new(pattern)
    assert(type(pattern) == "string", "Regex.new expects a pattern")
    local valid, reason = raw_validate(pattern)
    if not valid then error(reason or "invalid regex pattern", 2) end
    return setmetatable({Pattern = pattern}, {__index = Methods})
end
function Regex.Escape(text)
    assert(type(text) == "string", "Regex.Escape expects text")
    local result, reason = raw_escape(text)
    if result == nil then error(reason or "Regex.Escape failed", 2) end
    return result
end"#;

#[cfg(test)]
mod tests {
    use super::WRAPPER_SOURCE;

    #[test]
    fn wrapper_source_keeps_the_regex_surface() {
        for needle in [
            "Regex = {}",
            "function Regex.new(pattern)",
            "function Methods:Match(text)",
            "function Methods:Replace(text, replacement)",
            "function Regex.Escape(text)",
        ] {
            assert!(WRAPPER_SOURCE.contains(needle), "regex wrapper lost {needle:?}");
        }
        crate::scripts::luau::compile(WRAPPER_SOURCE).expect("regex wrapper source compiles");
    }
}