                                                   
   
                                                    
                                                                     
                                                                       
                                                                                    
                                                                        
                                                                             
                                                                           
                                                                      
                                                                               
   
                                   

use core::ffi::c_void;
use std::borrow::Cow;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use elixir_win::types::*;
use elixir_win::k32;
use guest::exec as guest_exec;

use crate::logging::trace;

const MAX_SOURCE: usize = 10 * 1024 * 1024;
const MAX_DIAGNOSTIC: usize = 4096;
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

pub fn running() -> bool {
    RUNNING.load(Ordering::SeqCst)
}

unsafe extern "system" fn worker(_parameter: *mut c_void) -> Dword {
    serve_loop();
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

        if connected && RUNNING.load(Ordering::SeqCst) {
            serve(pipe);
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

fn write_blob(pipe: Handle, text: &str) {
    let bytes = utf8_prefix(text, MAX_DIAGNOSTIC).as_bytes();
    let length = bytes.len() as u32;
    if !write_exact(pipe, &length.to_le_bytes()) {
        return;
    }
    if !bytes.is_empty() {
        let _ = write_exact(pipe, bytes);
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
    else if namecall_generic_probe { "elixir_namecall_generic_probe" }
    else if persistent { "Synapse X User Script" }
    else if identity_probe { "elixir_capability_probe_identity2" }
    else if tls_probe { "elixir_capability_probe_tls8" }
    else if probe { "elixir_capability_probe" }
    else { "external_ui" }
}

            
                           
                                                  

           
                                           
                                                                            
                                                                              
                                                                               
                                                                                   
     

           
                                                     
                                                                         
                                     
                                                                            
                                             
                                                                          
                                           
                                                                            
                                            
                                                                 
     
 

fn execute_on_vm_with_bytecode(source: &str, bytecode: Option<&[u8]>) -> (bool, String) {
                                                                           
                                                                       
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

fn compile_user_source(source: &str) -> Result<Vec<u8>, String> {
    crate::scripts::luau::compile_user(source).map_err(|error| {
        trace::error(&format!("compile failed: {error}"));
        truncate(format!("compilation failed: {error}"))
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

    let bytecode = match precompiled {
        Some(bytes) => Cow::Borrowed(bytes),
        None => match compile_user_source(source) {
            Ok(chunk) => Cow::Owned(chunk),
            Err(error) => return (false, error),
        },
    };
    trace::info(&format!(
        "compiled {} bytes of Luau for the guest",
        bytecode.len()
    ));

    let mode = guest_exec::active_mode();
    let chunk = user_chunk(source, persistent);
    let outcome = guest_exec::execute_bytecode(bytecode.as_ref(), chunk, mode);
    trace::notes("guest", &outcome.notes);
    if outcome.ok {
        trace::info("guest execution reported success");
        (true, truncate(outcome.returned))
    } else {
        trace::error(&format!("guest execution failed: {}", outcome.diagnostic));
        (false, truncate(outcome.diagnostic))
    }
}

fn execute(source: &str) -> (bool, String) {
                                                                            
                                                                               
                              
    let bytecode = match compile_user_source(source) {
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
    let owned = source.to_owned();
    match crate::scheduler::submit(move || execute_on_vm_with_bytecode(&owned, Some(&bytecode))) {
        Ok(result) => result,
        Err(reason) => (false, reason),
    }
}

                                                                             
                                                                        
                                                                              
                                                                              
pub(crate) fn execute_queued(source: &str) -> Result<(bool, String), String> {
    let bytecode = match compile_user_source(source) {
        Ok(chunk) => chunk,
        Err(error) => return Ok((false, error)),
    };
    if !crate::environment_skipped() {
        crate::prewarm_environment_bytecode()
            .map_err(|reason| truncate(format!("environment bytecode preparation failed: {reason}")))?;
        prepare_environment_on_vm()
            .map_err(|reason| truncate(format!("environment prelude failed: {reason}")))?;
    }
    let owned = source.to_owned();
    let result = crate::scheduler::submit(move || {
        execute_on_vm_with_bytecode(&owned, Some(&bytecode))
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
    for stage in 1..=crate::ENVIRONMENT_STAGE_COUNT {
        let (ok, message) = crate::scheduler::submit(move || {
            let result = guest_exec::with_persistent_capability_probe(true,
                || crate::ensure_environment_stage(stage));
            match result {
                Ok(_) => {
                    if stage == crate::ENVIRONMENT_STAGE_COUNT {
                        let generation = guest_exec::session_generation();
                        if generation == 0 {
                            return (false, "guest session changed during initialization".into());
                        }
                        *PERSISTENT_ENV_GENERATION.lock().unwrap_or_else(|p| p.into_inner()) =
                            Some(generation);
                    }
                    (true, String::new())
                }
                Err(reason) => (false, reason),
            }
        })?;
        if !ok { return Err(message); }
    }
    Ok(())
}

            
                    
                 
                    
                            

                            
                               
                         
                                                                                             
                                                                                     
                                                                
                            
             
                                                     
         
                                                                
     

                                                                        
                             
                                            
                                  
                                               
                                
                                      
                                                   
                                                             
                                              
                                              
                                                  
                                                                             
                        
                                          
                         
     

           
                                              
                         
                                                                   
                                          
                                                 
                                           
                                 
                                                                              
                                                         
                                 
                                                                                                
               
     

           
                                                                  
                                                                              
                                                                                
                                                        
                                                             
     

           
                                               
                                                                  
                                                                                 
                                                             
     

           
                                                               
                                              
                     
                                                                       
     
 

fn deferred_user_source(source: &str) -> String {
                                                                        
                                                                        
    let mut wrapped = String::with_capacity(source.len() + 540);
    wrapped.push_str("task.defer(function(...)\n\
        local initial_identity = getthreadidentity()\n\
        local target_identity = initial_identity\n\
        if initial_identity ~= 8 then\n\
            local elevated = pcall(setthreadidentity, 8)\n\
            if elevated and getthreadidentity() == 8 then target_identity = 8 end\n\
        end\n\
        local ok, result = pcall(function(...)\n");
    wrapped.push_str(source);
    wrapped.push_str("\nend, ...)\n\
        if getthreadidentity() ~= target_identity then\n\
            local restored, reason = pcall(setthreadidentity, target_identity)\n\
            if not restored then error(reason, 0) end\n\
        end\n\
        if not ok then error(result, 0) end\n\
        end)\nreturn \"queued\"");
    wrapped
}

fn execute_deferred(source: &str) -> (bool, String) {
    let (ok, result) = execute(&deferred_user_source(source));
    if !ok {
        return (false, result);
    }
                                                                          
                                                                        
    if result == "\"queued\"" {
        (true, "queued".into())
    } else {
        (false, "deferred user chunk did not acknowledge task queueing".into())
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
            let _ = write_exact(pipe, &[b'1']);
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
                        execute(&source)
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
                let _ = write_exact(pipe, &[b'1']);
            }
        }
        b'B' => {
            let mut flag = [0u8; 1];
            if read_exact(pipe, &mut flag) {
                crate::set_skip_environment(flag[0] != 0);
                trace::info(&format!("skip environment set to {}", flag[0] != 0));
                let _ = write_exact(pipe, &[b'1']);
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
                let _ = write_exact(pipe, &[b'1']);
            }
        }
        b'Q' => {
            trace::warn("detach requested");
            if !crate::retire_actor_environment() {
                trace::error("Actor environment is still active; detach refused");
                let _ = write_exact(pipe, &[b'0']);
                return;
            }
            if !crate::scheduler::uninstall() {
                trace::error("VM callback still active; detach refused");
                let _ = write_exact(pipe, &[b'0']);
                return;
            }
                                                                             
                                                               
            crate::ExecutorStop();
            let _ = write_exact(pipe, &[b'1']);
                                                                                
                                                                            
                                                   
        }
        other => {
            trace::warn(&format!("unknown command 0x{other:02x}"));
        }
    }
    unsafe {
        k32::FlushFileBuffers(pipe);
    }
}
