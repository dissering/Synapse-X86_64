                                                   
   
                                                    
                                                                     
                                                                       
                                                                                    
                                                                        
                                                                             
                                                                           
                                                                      
                                                                               
   
                                   

use core::ffi::c_void;
use std::borrow::Cow;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use elixir_win::types::*;
use elixir_win::k32;
use guest::exec as guest_exec;

use crate::communication::{console_log, error};
use crate::logging::trace;

const MAX_SOURCE: usize = 10 * 1024 * 1024;
const MAX_DIAGNOSTIC: usize = 16 * 1024;
const MAX_ERROR_BATCH: usize = 32;
const PROTOCOL_VERSION: u8 = b'3';

static RUNNING: AtomicBool = AtomicBool::new(false);
static STARTED: AtomicBool = AtomicBool::new(false);
static PERSISTENT_ENV_GENERATION: Mutex<Option<u64>> = Mutex::new(None);
static ENVIRONMENT_PREPARE_LOCK: Mutex<()> = Mutex::new(());

fn pipe_name() -> Vec<u16> {
    let tag = crate::pipe_tag();
    let pid = k32::process_id();
    let name = if tag.is_empty() {
        format!("\\\\.\\pipe\\elixir_lua_{pid}")
    } else {
        format!("\\\\.\\pipe\\elixir_lua_{tag}_{pid}")
    };
    string_to_wide(&name)
}

fn pipe_name_text() -> String {
    let tag = crate::pipe_tag();
    let pid = k32::process_id();
    if tag.is_empty() {
        format!("\\\\.\\pipe\\elixir_lua_{pid}")
    } else {
        format!("\\\\.\\pipe\\elixir_lua_{tag}_{pid}")
    }
}

pub fn start() -> bool {
    if STARTED.swap(true, Ordering::SeqCst) {
        return true;
    }
    RUNNING.store(true, Ordering::SeqCst);
    let handle = unsafe {
        k32::CreateThread(
            core::ptr::null_mut(),
            0,
            worker,
            core::ptr::null_mut(),
            0,
            core::ptr::null_mut(),
        )
    };
    if handle.is_null() {
        STARTED.store(false, Ordering::SeqCst);
        RUNNING.store(false, Ordering::SeqCst);
        trace::error(&format!(
            "CreateThread failed ({})",
            k32::last_error()
        ));
        return false;
    }
    unsafe { k32::CloseHandle(handle) };
    trace::info(&format!("control pipe {} starting", pipe_name_text()));
    true
}

pub fn stop() {
    if !RUNNING.swap(false, Ordering::SeqCst) {
        return;
    }
    let name = pipe_name();
    let wake = unsafe {
        k32::CreateFileW(
            name.as_ptr(),
            GENERIC_READ | GENERIC_WRITE,
            0,
            core::ptr::null_mut(),
            OPEN_EXISTING,
            0,
            core::ptr::null_mut(),
        )
    };
    if wake != INVALID_HANDLE_VALUE && !wake.is_null() {
        unsafe { k32::CloseHandle(wake) };
    }
    trace::info("control pipe stop requested");
}

unsafe extern "system" fn worker(_parameter: *mut c_void) -> Dword {
    if catch_unwind(AssertUnwindSafe(serve_loop)).is_err() {
        trace::error("control pipe worker panicked; control channel stopped");
    }
    0
}

fn serve_loop() {
    let name = pipe_name();
    while RUNNING.load(Ordering::SeqCst) {
        let pipe = unsafe {
            k32::CreateNamedPipeW(
                name.as_ptr(),
                PIPE_ACCESS_DUPLEX,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
                1,
                65536,
                65536,
                0,
                core::ptr::null_mut(),
            )
        };
        if pipe.is_null() || pipe == INVALID_HANDLE_VALUE {
            trace::error(&format!(
                "CreateNamedPipeW failed ({})",
                k32::last_error()
            ));
            break;
        }

        let connected = unsafe { k32::ConnectNamedPipe(pipe, core::ptr::null_mut()) } != 0
            || k32::last_error() == ERROR_PIPE_CONNECTED;

        if connected && RUNNING.load(Ordering::SeqCst)
            && catch_unwind(AssertUnwindSafe(|| serve(pipe))).is_err()
        {
            trace::error("control pipe request handler panicked; connection dropped");
        }

        unsafe {
            k32::DisconnectNamedPipe(pipe);
            k32::CloseHandle(pipe);
        }
    }
    trace::info("control pipe loop exited");
}

fn read_exact(pipe: Handle, buffer: &mut [u8]) -> bool {
    let mut done = 0usize;
    while done < buffer.len() {
        let mut received: Dword = 0;
        let ok = unsafe {
            k32::ReadFile(
                pipe,
                buffer[done..].as_mut_ptr() as Lpvoid,
                (buffer.len() - done) as Dword,
                &mut received,
                core::ptr::null_mut(),
            )
        };
        if ok == 0 || received == 0 {
            return false;
        }
        done += received as usize;
    }
    true
}

fn write_exact(pipe: Handle, buffer: &[u8]) -> bool {
    let mut done = 0usize;
    while done < buffer.len() {
        let mut written: Dword = 0;
        let ok = unsafe {
            k32::WriteFile(
                pipe,
                buffer[done..].as_ptr() as Lpcvoid,
                (buffer.len() - done) as Dword,
                &mut written,
                core::ptr::null_mut(),
            )
        };
        if ok == 0 || written == 0 {
            return false;
        }
        done += written as usize;
    }
    true
}

fn write_bounded_blob(pipe: Handle, text: &str, limit: usize) -> bool {
    let bytes = utf8_prefix(text, limit).as_bytes();
    let length = bytes.len() as u32;
    if !write_exact(pipe, &length.to_le_bytes()) {
        return false;
    }
    bytes.is_empty() || write_exact(pipe, bytes)
}

fn write_blob(pipe: Handle, text: &str) {
    let _ = write_bounded_blob(pipe, text, MAX_DIAGNOSTIC);
}

fn panic_text(payload: Box<dyn std::any::Any + Send>) -> String {
    if let Some(text) = payload.downcast_ref::<&str>() {
        (*text).to_string()
    } else if let Some(text) = payload.downcast_ref::<String>() {
        text.clone()
    } else {
        "non-string panic payload".to_string()
    }
}

fn read_source(pipe: Handle) -> Option<String> {
    let mut size_bytes = [0u8; 4];
    if !read_exact(pipe, &mut size_bytes) {
        return None;
    }
    let size = u32::from_le_bytes(size_bytes) as usize;
    if size == 0 || size > MAX_SOURCE {
        return None;
    }
    let mut source = vec![0u8; size];
    if !read_exact(pipe, &mut source) {
        return None;
    }
    String::from_utf8(source).ok()
}

fn utf8_prefix(text: &str, limit: usize) -> &str {
    let mut end = text.len().min(limit);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

fn truncate(mut text: String) -> String {
    let end = utf8_prefix(&text, MAX_DIAGNOSTIC).len();
    text.truncate(end);
    text
}

fn identity8_user_probe(source: &str) -> bool {
    source.starts_with("-- @identity8-user-probe\n")
        || source.starts_with("-- @identity8-user-probe\r\n")
}

fn user_chunk(source: &str, persistent: bool) -> &'static str {
    let identity_probe = source.starts_with("-- @capability-probe-identity2\n")
        || source.starts_with("-- @capability-probe-identity2\r\n");
    let tls_probe = source.starts_with("-- @capability-probe-tls8\n")
        || source.starts_with("-- @capability-probe-tls8\r\n");
    let probe = source.starts_with("-- @capability-probe\n")
        || source.starts_with("-- @capability-probe\r\n");
    let namecall_generic_probe = source.starts_with("-- @namecall-generic-probe\n")
        || source.starts_with("-- @namecall-generic-probe\r\n");
    if identity8_user_probe(source) { "external_ui_identity8_probe" }
    else if namecall_generic_probe { "synx_namecall_generic_probe" }
    else if persistent { "Synapse X User Script" }
    else if identity_probe { "synx_capability_probe_identity2" }
    else if tls_probe { "synx_capability_probe_tls8" }
    else if probe { "synx_capability_probe" }
    else { "external_ui" }
}

            
                           
                                                  

           
                                           
                                                                            
                                                                              
                                                                               
                                                                                   
     

           
                                                     
                                                                         
                                     
                                                                            
                                             
                                                                          
                                           
                                                                            
                                            
                                                                 
     
 

fn execute_on_vm_with_bytecode(source: &str, bytecode: Option<&[u8]>) -> (bool, String) {
    match catch_unwind(AssertUnwindSafe(|| execute_on_vm_with_bytecode_inner(source, bytecode))) {
        Ok(result) => result,
        Err(payload) => {
            let detail = panic_text(payload);
            trace::error(&format!("execution panicked: {detail}"));
            (false, truncate(error::format_internal_error("script execution", &detail)))
        }
    }
}

fn execute_on_vm_with_bytecode_inner(source: &str, bytecode: Option<&[u8]>) -> (bool, String) {
                                                                           
                                                                       
    let bounded_probe = source.starts_with("-- @capability-probe\n")
        || source.starts_with("-- @capability-probe\r\n")
        || source.starts_with("-- @capability-probe-identity2\n")
        || source.starts_with("-- @capability-probe-identity2\r\n")
        || source.starts_with("-- @capability-probe-tls8\n")
        || source.starts_with("-- @capability-probe-tls8\r\n");
    let persistent = !bounded_probe && !crate::environment_skipped();
    let namecall_generic_probe = source.starts_with("-- @namecall-generic-probe\n")
        || source.starts_with("-- @namecall-generic-probe\r\n");
    if namecall_generic_probe && !persistent {
        return (false, "generic NAMECALL probe requires a fresh executor environment".into());
    }
    if identity8_user_probe(source) && !persistent {
        return (false, "identity-8 user probe requires a fresh executor environment".into());
    }
    guest_exec::with_persistent_capability_probe(persistent,
        || execute_on_vm_inner(source, bytecode, persistent))
}

fn compile_user_source(source: &str, source_name: &str) -> Result<Vec<u8>, String> {
    crate::scripts::luau::compile_user(source).map_err(|error| {
        trace::error(&format!("compile failed: {error}"));
        truncate(error::format_compile_error(source_name, &error))
    })
}

fn execute_on_vm_inner(source: &str, precompiled: Option<&[u8]>, persistent: bool) -> (bool, String) {
    if !crate::environment_skipped() {
        let generation = guest_exec::session_generation();
        let installed = *PERSISTENT_ENV_GENERATION.lock().unwrap_or_else(|p| p.into_inner());
        if generation == 0 || installed != Some(generation) {
            return (false, "executor environment changed before user execution; retry the request".into());
        }
    }

    let chunk = user_chunk(source, persistent);
    let bytecode = match precompiled {
        Some(bytes) => Cow::Borrowed(bytes),
        None => match compile_user_source(source, chunk) {
            Ok(chunk) => Cow::Owned(chunk),
            Err(error) => return (false, error),
        },
    };
    trace::info(&format!(
        "compiled {} bytes of Luau for the guest",
        bytecode.len()
    ));

    let mode = guest_exec::active_mode();
    let outcome = guest_exec::execute_bytecode(bytecode.as_ref(), chunk, mode);
    trace::notes("guest", &outcome.notes);
    if outcome.ok {
        trace::info("guest execution reported success");
        (true, truncate(outcome.returned))
    } else {
        let report = error::format_guest_failure(chunk, outcome.faulted, &outcome.diagnostic);
        trace::error(&format!("guest execution failed: {}", outcome.diagnostic.replace('\n', " | ")));
        (false, truncate(report))
    }
}

fn execute(source: String) -> (bool, String) {
                                                                            
                                                                               
                              
    let bytecode = match compile_user_source(&source, "Synapse X User Script") {
        Ok(chunk) => chunk,
        Err(error) => return (false, error),
    };
    if !crate::environment_skipped() {
        if let Err(reason) = crate::prewarm_environment_bytecode() {
            return (false, truncate(format!("environment bytecode preparation failed: {reason}")));
        }
        if let Err(reason) = prepare_environment_on_vm() {
            return (false, truncate(format!("environment prelude failed: {reason}")));
        }
    }
    match crate::scheduler::submit(move || execute_on_vm_with_bytecode(&source, Some(&bytecode))) {
        Ok(result) => result,
        Err(reason) => (false, reason),
    }
}

                                                                             
                                                                        
                                                                              
                                                                              
pub(crate) fn execute_queued(source: &str) -> Result<(bool, String), String> {
    // Teleport-queued scripts are top-level user scripts too: schedule them
    // through the same task.defer wrapper as the UI so waits, WaitForChild and
    // bridge yields run on a real yieldable Roblox thread.
    let wrapped = deferred_user_source(source);
    let persistent = !crate::environment_skipped();
    let bytecode = match compile_user_source(&wrapped, user_chunk(&wrapped, persistent)) {
        Ok(chunk) => chunk,
        Err(error) => return Ok((false, error)),
    };
    if !crate::environment_skipped() {
        crate::prewarm_environment_bytecode()
            .map_err(|reason| truncate(format!("environment bytecode preparation failed: {reason}")))?;
        prepare_environment_on_vm()
            .map_err(|reason| truncate(format!("environment prelude failed: {reason}")))?;
    }
    let result = crate::scheduler::submit(move || {
        execute_on_vm_with_bytecode(&wrapped, Some(&bytecode))
    })?;
    if !result.0 && result.1.starts_with("executor environment changed before user execution") {
        return Err(truncate(format!("environment prelude failed: {}", result.1)));
    }
    Ok(result)
}

fn prepare() -> (bool, String) {
    if crate::environment_skipped() {
        return (false, "executor environment is disabled".into());
    }
    if let Err(reason) = crate::prewarm_environment_bytecode() {
        return (false, truncate(format!("environment bytecode preparation failed: {reason}")));
    }
    match prepare_environment_on_vm() {
        Ok(()) => (true, "environment installed".into()),
        Err(reason) => (false, truncate(reason)),
    }
}

fn prepare_environment_on_vm() -> Result<(), String> {
    // The UI request thread, execution thread, and teleport watcher can race to
    // rebuild the environment after a server hop; serialize the staged install.
    let _prepare = ENVIRONMENT_PREPARE_LOCK.lock().unwrap_or_else(|p| p.into_inner());
    let generation = guest_exec::session_generation();
    if generation != 0 && *PERSISTENT_ENV_GENERATION.lock()
        .unwrap_or_else(|p| p.into_inner()) == Some(generation) {
        return Ok(());
    }
    let (ok, message) = crate::scheduler::submit(move || {
        let result = guest_exec::with_persistent_capability_probe(true, || -> Result<(), String> {
            for stage in 1..=crate::ENVIRONMENT_STAGE_COUNT {
                crate::ensure_environment_stage(stage)?;
            }
            Ok(())
        });
        match result {
            Ok(()) => {
                let generation = guest_exec::session_generation();
                if generation == 0 {
                    return (false, "guest session changed during initialization".into());
                }
                *PERSISTENT_ENV_GENERATION.lock().unwrap_or_else(|p| p.into_inner()) =
                    Some(generation);
                (true, String::new())
            }
            Err(reason) => (false, reason),
        }
    })?;
    if !ok { return Err(message); }
    Ok(())
}

            
                    
                 
                    
                            

                            
                               
                         
                                                                                             
                                                                                     
                                                                
                            
             
                                                     
         
                                                                
     

                                                                        
                             
                                            
                                  
                                               
                                
                                      
                                                   
                                                             
                                              
                                              
                                                  
                                                                             
                        
                                          
                         
     

           
                                              
                         
                                                                   
                                          
                                                 
                                           
                                 
                                                                              
                                                         
                                 
                                                                                                
               
     

           
                                                                  
                                                                              
                                                                                
                                                        
                                                             
     

           
                                               
                                                                  
                                                                                 
                                                             
     

           
                                                               
                                              
                     
                                                                       
     
 

const DEFERRED_PREFIX: &str = r#"task.defer(function(...)
        local __synx_initial_identity = getthreadidentity()
        local __synx_target_identity = __synx_initial_identity
        if __synx_initial_identity ~= 8 then
            local __synx_elevated = pcall(setthreadidentity, 8)
            if __synx_elevated and getthreadidentity() == 8 then __synx_target_identity = 8 end
        end
        local function __synx_error_handler(__synx_reason)
            local __synx_message = "unknown error"
            local __synx_message_ok, __synx_text = pcall(tostring, __synx_reason)
            if __synx_message_ok and type(__synx_text) == "string" and #__synx_text > 0 then
                __synx_message = __synx_text
            end
            local __synx_trace = __synx_message
            if type(debug) == "table" and type(debug.traceback) == "function" then
                local __synx_trace_ok, __synx_traced = pcall(debug.traceback, __synx_message, 2)
                if __synx_trace_ok and type(__synx_traced) == "string" and #__synx_traced > 0 then
                    local __synx_kept = {}
                    local __synx_first = true
                    for __synx_line in string.gmatch(__synx_traced, "[^\r\n]+") do
                        if __synx_first then
                            __synx_kept[#__synx_kept + 1] = __synx_line
                            __synx_first = false
                        elseif string.sub(__synx_line, 1, 5) ~= "synx_"
                            and string.sub(__synx_line, 1, 9) ~= "__synx_"
                            and string.sub(__synx_line, 1, 7) ~= "elixir_"
                            and not string.find(__synx_line, "function __synx_", 1, true)
                            and not string.find(__synx_line, "function synx_", 1, true) then
                            __synx_kept[#__synx_kept + 1] = __synx_line
                        end
                    end
                    __synx_trace = table.concat(__synx_kept, "\n")
                end
            end
            -- Record the error even when the UI console is off: the UI still
            -- persists the error ring to errors.log. The shared helper forwards
            -- to Roblox's console exactly once when the UI console is off.
            local __synx_report = rawget(getgenv(), "__synx_report_error_raw")
            if type(__synx_report) == "function" then
                pcall(__synx_report, "runtime", "Synapse X User Script", __synx_message, __synx_trace)
            else
                local __synx_native = rawget(getgenv(), "__synx_report_script_error_raw")
                local __synx_reported = false
                if type(__synx_native) == "function" then
                    __synx_reported = pcall(__synx_native, "runtime", "Synapse X User Script", __synx_message, __synx_trace)
                end
                local __synx_console_on = true
                local __synx_enabled = rawget(getgenv(), "__synx_console_enabled_raw")
                if type(__synx_enabled) == "function" then
                    local __synx_ok_on, __synx_on = pcall(__synx_enabled)
                    if __synx_ok_on and __synx_on == false then __synx_console_on = false end
                end
                if not __synx_reported or not __synx_console_on then
                    pcall(warn, "[Synapse X] Runtime Error\n" .. __synx_trace)
                end
            end
            return __synx_trace
        end
        local __synx_ok = xpcall(function(...)
"#;

const DEFERRED_SUFFIX: &str = r#"
end, __synx_error_handler, ...)
        if getthreadidentity() ~= __synx_target_identity then
            local __synx_restored, __synx_restore_reason = pcall(setthreadidentity, __synx_target_identity)
            if not __synx_restored then
                local __synx_reason = tostring(__synx_restore_reason)
                local __synx_report = rawget(getgenv(), "__synx_report_error_raw")
                if type(__synx_report) == "function" then
                    pcall(__synx_report, "internal", "Synapse X Executor",
                        "identity restore failed: " .. __synx_reason, __synx_reason)
                else
                    local __synx_native = rawget(getgenv(), "__synx_report_script_error_raw")
                    local __synx_reported = false
                    if type(__synx_native) == "function" then
                        __synx_reported = pcall(__synx_native, "internal", "Synapse X Executor",
                            "identity restore failed: " .. __synx_reason, __synx_reason)
                    end
                    if not __synx_reported then
                        pcall(warn, "[Synapse X] Internal Executor Error\nidentity restore failed: " .. __synx_reason)
                    end
                end
            end
        end
        if not __synx_ok then return end
        end)
return "queued""#;

fn deferred_user_source(source: &str) -> String {
    let mut wrapped = String::with_capacity(
        DEFERRED_PREFIX.len() + source.len() + DEFERRED_SUFFIX.len(),
    );
    wrapped.push_str(DEFERRED_PREFIX);
    wrapped.push_str(source);
    wrapped.push_str(DEFERRED_SUFFIX);
    wrapped
}

fn execute_deferred(source: &str) -> (bool, String) {
    let (ok, result) = execute(deferred_user_source(source));
    if !ok {
        return (false, result);
    }
    if result == "\"queued\"" {
        (true, "queued".into())
    } else {
        (false, truncate(error::format_internal_error(
            "deferred execution",
            "deferred user chunk did not acknowledge task queueing",
        )))
    }
}

fn serve(pipe: Handle) {
    let mut command = [0u8; 1];
    if !read_exact(pipe, &mut command) {
        return;
    }
    match command[0] {
        b'P' => {
            let ok = guest_exec::is_ready();
            trace::info(&format!("probe: ready={ok}"));
            let _ = write_exact(pipe, b"1");
        }
        b'V' => {
            let _ = write_exact(pipe, &[PROTOCOL_VERSION]);
        }
        b'I' => {
            let identity = guest_exec::identity();
            trace::info(&format!("identity: {identity}"));
            write_blob(pipe, &identity);
        }
        b'D' => {
            let diagnostic = guest_exec::diagnose();
            trace::info(&format!("diagnose: {diagnostic}"));
            write_blob(pipe, &diagnostic);
        }
        b'W' => {
            let (ok, diagnostic) = prepare();
            let _ = write_exact(pipe, &[if ok { b'1' } else { b'0' }]);
            write_blob(pipe, &diagnostic);
        }
        b'E' | b'A' | b'X' => {
            let detailed = command[0] != b'E';
            let (ok, diagnostic) = match read_source(pipe) {
                Some(source) => {
                    trace::info(&format!(
                        "execute request: {} bytes, detailed={detailed}",
                        source.len()
                    ));
                    if command[0] == b'A' {
                        execute_deferred(&source)
                    } else {
                        execute(source)
                    }
                }
                None => (false, "invalid source length, UTF-8 or incomplete request".to_string()),
            };
            let status = if ok { b'1' } else { b'0' };
            let _ = write_exact(pipe, &[status]);
            if detailed {
                write_blob(pipe, &diagnostic);
            }
        }
        b'C' => {
            let mut flag = [0u8; 1];
            if read_exact(pipe, &mut flag) {
                let enabled = flag[0] != 0;
                console_log::set_enabled(enabled);
                trace::info(&format!("console output enabled set to {enabled}"));
                let _ = write_exact(pipe, b"1");
            }
        }
        b'R' => {
            let mut request = [0u8; 8];
            if !read_exact(pipe, &mut request) {
                return;
            }
            let after_id = u64::from_le_bytes(request);
            let batch = error::batch_since(after_id, MAX_ERROR_BATCH);
            if !write_exact(pipe, &(batch.len() as u32).to_le_bytes()) {
                return;
            }
            for record in batch {
                if !write_exact(pipe, &record.id.to_le_bytes())
                    || !write_exact(pipe, &[record.kind.code()])
                    || !write_bounded_blob(pipe, &record.source, error::MAX_ERROR_SOURCE)
                    || !write_bounded_blob(pipe, &record.message, error::MAX_ERROR_MESSAGE)
                    || !write_bounded_blob(pipe, &record.traceback, error::MAX_ERROR_TRACEBACK) {
                    return;
                }
            }
        }
        b'O' => {
            let mut request = [0u8; 8];
            if !read_exact(pipe, &mut request) {
                return;
            }
            let after_id = u64::from_le_bytes(request);
            let batch: Vec<_> = console_log::output_since(after_id)
                .into_iter().take(console_log::MAX_OUTPUT_BATCH).collect();
            if !write_exact(pipe, &(batch.len() as u32).to_le_bytes()) {
                return;
            }
            for record in batch {
                if !write_exact(pipe, &record.id.to_le_bytes())
                    || !write_exact(pipe, &[record.level.code()])
                    || !write_bounded_blob(pipe, &record.text, console_log::MAX_OUTPUT_TEXT) {
                    return;
                }
            }
        }
        b'T' => {
            let text = crate::probe_layout();
            trace::info(&format!("layout probe:\n{text}"));
            write_blob(pipe, &text);
        }
        b'L' => {
            let mut flag = [0u8; 1];
            if read_exact(pipe, &mut flag) {
                let enabled = flag[0] != 0;
                guest_exec::set_lift_identity(enabled);
                trace::info(&format!("identity lift set to {enabled}"));
                let _ = write_exact(pipe, b"1");
            }
        }
        b'B' => {
            let mut flag = [0u8; 1];
            if read_exact(pipe, &mut flag) {
                crate::set_skip_environment(flag[0] != 0);
                trace::info(&format!("skip environment set to {}", flag[0] != 0));
                let _ = write_exact(pipe, b"1");
            }
        }
        b'M' => {
            let mut mode = [0u8; 2];
            if read_exact(pipe, &mut mode) {
                let selected = match mode[0] {
                    0 => Some(guest_exec::OpcodeMode::Auto),
                    1 => Some(guest_exec::OpcodeMode::Raw),
                    2 => Some(guest_exec::OpcodeMode::Wire),
                    _ => None,
                };
                guest_exec::set_mode(selected);
                trace::info(&format!(
                    "opcode mode set to {:?} (wire {:#04x} {:#04x})",
                    selected, mode[0], mode[1]
                ));
                let _ = write_exact(pipe, b"1");
            }
        }
        b'Q' => {
            trace::warn("detach requested");
            if !crate::retire_actor_environment() {
                trace::error("Actor environment is still active; detach refused");
                let _ = write_exact(pipe, b"0");
                return;
            }
            if !crate::scheduler::uninstall() {
                trace::error("VM callback still active; detach refused");
                let _ = write_exact(pipe, b"0");
                return;
            }
                                                                             
                                                               
            crate::ExecutorStop();
            let _ = write_exact(pipe, b"1");
                                                                                
                                                                            
                                                   
        }
        other => {
            trace::warn(&format!("unknown command 0x{other:02x}"));
        }
    }
    unsafe {
        k32::FlushFileBuffers(pipe);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deferred_wrapper_reports_errors_with_traceback() {
        let wrapped = deferred_user_source("error('boom')");
        assert!(wrapped.contains("xpcall(function(...)"));
        assert!(wrapped.contains("__synx_report_error_raw"));
        assert!(wrapped.contains("__synx_report_script_error_raw"));
        assert!(wrapped.contains("debug.traceback"));
        assert!(wrapped.contains("[Synapse X] Runtime Error"));
        let bytecode = crate::scripts::luau::compile(&wrapped);
        assert!(bytecode.is_ok(), "deferred wrapper failed to compile: {:?}", bytecode.err());
    }

    #[test]
    #[ignore = "latency benchmark; run explicitly with --ignored --nocapture"]
    fn latency_deferred_wrap_and_source_handling() {
        use std::hint::black_box;
        use std::time::Instant;

        const ITERATIONS: usize = 100;
        for target in [5 * 1024usize, 250 * 1024usize] {
            let source = crate::scripts::luau::latency_support::representative_script(target);
            let _ = black_box(deferred_user_source(&source));
            let mut wrap = Vec::with_capacity(ITERATIONS);
            let mut wrap_clone = Vec::with_capacity(ITERATIONS);
            let mut utf8 = Vec::with_capacity(ITERATIONS);
            for _ in 0..ITERATIONS {
                let started = Instant::now();
                let wrapped = deferred_user_source(&source);
                wrap.push(started.elapsed().as_nanos());
                let wrapped_len = wrapped.len();
                let wrapped_capacity = wrapped.capacity();
                let started = Instant::now();
                let owned = wrapped.to_owned();
                wrap_clone.push(started.elapsed().as_nanos());
                black_box(owned);

                let raw = source.clone().into_bytes();
                let started = Instant::now();
                let text = String::from_utf8(raw).expect("source is UTF-8");
                utf8.push(started.elapsed().as_nanos());
                black_box(text);
                if wrapped_len == 0 || wrapped_capacity == 0 { unreachable!(); }
            }
            println!(
                "deferred_user_source source_bytes={} wrapped_bytes={} capacity={} wrap_median_us={:.2} wrap_min_us={:.2} clone_median_us={:.2} utf8_validate_median_us={:.2}",
                source.len(),
                deferred_user_source(&source).len(),
                deferred_user_source(&source).capacity(),
                crate::scripts::luau::latency_support::median_us(&mut wrap),
                crate::scripts::luau::latency_support::min_us(&wrap),
                crate::scripts::luau::latency_support::median_us(&mut wrap_clone),
                crate::scripts::luau::latency_support::median_us(&mut utf8),
            );
        }
    }

    #[test]
    #[ignore = "latency benchmark; run explicitly with --ignored --nocapture"]
    fn latency_source_buffer_allocation() {
        use std::hint::black_box;
        use std::time::Instant;

        const ITERATIONS: usize = 100;
        for size in [5 * 1024usize, 250 * 1024, 10 * 1024 * 1024] {
            let mut samples = Vec::with_capacity(ITERATIONS);
            for _ in 0..ITERATIONS {
                let started = Instant::now();
                let buffer = vec![0u8; size];
                samples.push(started.elapsed().as_nanos());
                black_box(&buffer);
            }
            samples.sort_unstable();
            println!(
                "source_buffer_zeroed bytes={} median_us={:.3} min_us={:.3}",
                size,
                samples[ITERATIONS / 2] as f64 / 1000.0,
                samples[0] as f64 / 1000.0,
            );
        }
    }

    #[test]
    #[ignore = "latency benchmark; run explicitly with --ignored --nocapture"]
    fn latency_pipe_read_chunking() {
        use std::time::Instant;

        const PAYLOAD: usize = 250 * 1024;
        const ROUNDS: usize = 20;
        let mut counter = 0u32;
        for buffer_size in [65536u32, 1024 * 1024] {
            let mut samples = Vec::with_capacity(ROUNDS);
            for _ in 0..ROUNDS {
                counter += 1;
                let name = string_to_wide(&format!(
                    "\\\\.\\pipe\\synx_latency_{}_{counter}", std::process::id()));
                let (ready_tx, ready_rx) = std::sync::mpsc::channel();
                let (done_tx, done_rx) = std::sync::mpsc::channel();
                let server_name = name.clone();
                let server = std::thread::spawn(move || {
                    let pipe = unsafe {
                        k32::CreateNamedPipeW(
                            server_name.as_ptr(),
                            PIPE_ACCESS_DUPLEX,
                            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
                            1,
                            buffer_size,
                            buffer_size,
                            0,
                            core::ptr::null_mut(),
                        )
                    };
                    assert!(!pipe.is_null() && pipe != INVALID_HANDLE_VALUE);
                    let _ = ready_tx.send(());
                    let connected = unsafe { k32::ConnectNamedPipe(pipe, core::ptr::null_mut()) } != 0
                        || k32::last_error() == ERROR_PIPE_CONNECTED;
                    assert!(connected);
                    let mut payload = vec![0u8; PAYLOAD];
                    let started = Instant::now();
                    let ok = read_exact(pipe, &mut payload);
                    let elapsed = started.elapsed();
                    let _ = done_tx.send((ok, elapsed));
                    unsafe {
                        k32::DisconnectNamedPipe(pipe);
                        k32::CloseHandle(pipe);
                    }
                });
                ready_rx.recv().expect("server ready");
                let client = unsafe {
                    k32::CreateFileW(
                        name.as_ptr(),
                        GENERIC_READ | GENERIC_WRITE,
                        0,
                        core::ptr::null_mut(),
                        OPEN_EXISTING,
                        0,
                        core::ptr::null_mut(),
                    )
                };
                assert!(!client.is_null() && client != INVALID_HANDLE_VALUE);
                let payload = vec![7u8; PAYLOAD];
                assert!(write_exact(client, &payload));
                let (ok, elapsed) = done_rx.recv().expect("server result");
                unsafe { k32::CloseHandle(client) };
                server.join().expect("server thread");
                assert!(ok);
                samples.push(elapsed.as_nanos());
            }
            samples.sort_unstable();
            println!(
                "pipe_read_buffered buffer_bytes={} payload_bytes={} median_us={:.2} min_us={:.2}",
                buffer_size,
                PAYLOAD,
                samples[ROUNDS / 2] as f64 / 1000.0,
                samples[0] as f64 / 1000.0,
            );
        }
    }

    #[test]
    fn error_text_formatting_round_trips_through_guest_failure() {
        let report = error::format_guest_failure(
            "Synapse X User Script",
            false,
            "chunk raised (pcall status 1): Synapse X User Script:4: attempt to call a nil value",
        );
        assert!(report.contains("Kind: runtime"));
        assert!(report.contains("Source: Synapse X User Script"));
        assert!(report.contains("attempt to call a nil value"));
    }

    fn read_blob(pipe: Handle) -> String {
        let mut length = [0u8; 4];
        assert!(read_exact(pipe, &mut length));
        let mut bytes = vec![0u8; u32::from_le_bytes(length) as usize];
        assert!(read_exact(pipe, &mut bytes));
        String::from_utf8(bytes).expect("error batch blob is UTF-8")
    }

    #[test]
    fn error_poll_batch_round_trips_over_the_pipe() {
        use std::sync::atomic::AtomicU32;
        static COUNTER: AtomicU32 = AtomicU32::new(0);

        let _guard = error::TEST_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        error::clear();
        let first = error::record(
            error::ScriptErrorKind::Runtime, "unit source", "first message", "first trace");
        let second = error::record(
            error::ScriptErrorKind::Syntax, "unit source", "second message", "");
        let after_id = first.id.saturating_sub(1);

        let name = string_to_wide(&format!(
            "\\\\.\\pipe\\synx_error_batch_{}_{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::SeqCst)
        ));
        let (ready_tx, ready_rx) = std::sync::mpsc::channel();
        let server_name = name.clone();
        let server = std::thread::spawn(move || {
            let pipe = unsafe {
                k32::CreateNamedPipeW(
                    server_name.as_ptr(),
                    PIPE_ACCESS_DUPLEX,
                    PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
                    1, 65536, 65536, 0, core::ptr::null_mut(),
                )
            };
            assert!(!pipe.is_null() && pipe != INVALID_HANDLE_VALUE);
            let _ = ready_tx.send(());
            let connected = unsafe { k32::ConnectNamedPipe(pipe, core::ptr::null_mut()) } != 0
                || k32::last_error() == ERROR_PIPE_CONNECTED;
            assert!(connected);
            serve(pipe);
            unsafe {
                k32::DisconnectNamedPipe(pipe);
                k32::CloseHandle(pipe);
            }
        });
        ready_rx.recv().expect("server ready");
        let client = unsafe {
            k32::CreateFileW(
                name.as_ptr(),
                GENERIC_READ | GENERIC_WRITE,
                0,
                core::ptr::null_mut(),
                OPEN_EXISTING,
                0,
                core::ptr::null_mut(),
            )
        };
        assert!(!client.is_null() && client != INVALID_HANDLE_VALUE);
        let mut request = [0u8; 9];
        request[0] = b'R';
        request[1..].copy_from_slice(&after_id.to_le_bytes());
        assert!(write_exact(client, &request));
        let mut count = [0u8; 4];
        assert!(read_exact(client, &mut count));
        assert_eq!(u32::from_le_bytes(count), 2);
        for expected in [&first, &second] {
            let mut id = [0u8; 8];
            let mut kind = [0u8; 1];
            assert!(read_exact(client, &mut id));
            assert!(read_exact(client, &mut kind));
            assert_eq!(u64::from_le_bytes(id), expected.id);
            assert_eq!(kind[0], expected.kind.code());
            assert_eq!(read_blob(client), expected.source);
            assert_eq!(read_blob(client), expected.message);
            assert_eq!(read_blob(client), expected.traceback);
        }
        unsafe { k32::CloseHandle(client) };
        server.join().expect("server thread");
    }
}
