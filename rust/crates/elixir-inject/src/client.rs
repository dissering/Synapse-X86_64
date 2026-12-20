                                          
   
                                                                               
                                                      

use elixir_win::k32;
use elixir_win::types::*;

use crate::log;

pub fn pipe_name(pid: u32) -> String {
    format!("\\\\.\\pipe\\elixir_lua_{pid}")
}

struct Pipe {
    handle: Handle,
}

impl Pipe {
    fn open(pid: u32) -> Option<Self> {
        let name = string_to_wide(&pipe_name(pid));
                                                                           
                                                                             
                                                                          
                                                                            
        for attempt in 0..8 {
            let handle = unsafe {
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
            if !handle.is_null() && handle != INVALID_HANDLE_VALUE {
                return Some(Self { handle });
            }
            let error = unsafe { k32::GetLastError() };
            if !matches!(error, 2 | 231) || attempt == 7 {
                break;
            }
            unsafe { k32::Sleep(25) };
        }
        None
    }

    fn read_exact(&self, buffer: &mut [u8]) -> bool {
        let mut done = 0usize;
        while done < buffer.len() {
            let mut received: Dword = 0;
            let ok = unsafe {
                k32::ReadFile(
                    self.handle,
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

    fn write_all(&self, buffer: &[u8]) -> bool {
        let mut done = 0usize;
        while done < buffer.len() {
            let mut written: Dword = 0;
            let ok = unsafe {
                k32::WriteFile(
                    self.handle,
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

    fn read_blob(&self) -> Option<String> {
        let mut size_bytes = [0u8; 4];
        if !self.read_exact(&mut size_bytes) {
            return None;
        }
        let size = u32::from_le_bytes(size_bytes) as usize;
        if size > 1024 * 1024 {
            return None;
        }
        if size == 0 {
            return Some(String::new());
        }
        let mut buffer = vec![0u8; size];
        if !self.read_exact(&mut buffer) {
            return None;
        }
        Some(String::from_utf8_lossy(&buffer).into_owned())
    }
}

impl Drop for Pipe {
    fn drop(&mut self) {
        unsafe {
            k32::CloseHandle(self.handle);
        }
    }
}

fn with_pipe<T>(pid: u32, body: impl FnOnce(&Pipe) -> T) -> Option<T> {
    Pipe::open(pid).map(|pipe| body(&pipe))
}

                                                                           
                                                                               
                                                                                 
pub fn wait_for_pipe(pid: u32, timeout_ms: u64) -> bool {
    let deadline = crate::log::now_millis() + timeout_ms as u128;
    let mut attempts = 0usize;
    while crate::log::now_millis() < deadline {
        attempts += 1;
        if matches!(probe(pid), Ok(true)) {
            log::ok(&format!(
                "control pipe {} answered after {attempts} attempt(s)",
                pipe_name(pid)
            ));
            return true;
        }
        unsafe { k32::Sleep(100) };
    }
    log::error(&format!(
        "control pipe {} never appeared within {timeout_ms} ms",
        pipe_name(pid)
    ));
    false
}

pub fn probe(pid: u32) -> Result<bool, String> {
    with_pipe(pid, |pipe| {
        if !pipe.write_all(&[b'P']) {
            return Err("write of the probe byte failed".to_string());
        }
        let mut answer = [0u8; 1];
        if !pipe.read_exact(&mut answer) {
            return Err("no answer to the probe".to_string());
        }
        Ok(answer[0] == b'1')
    })
    .unwrap_or_else(|| Err(format!("pipe {} is not connectable", pipe_name(pid))))
}

pub fn version(pid: u32) -> Result<u8, String> {
    with_pipe(pid, |pipe| {
        if !pipe.write_all(&[b'V']) {
            return Err("write of the version byte failed".to_string());
        }
        let mut answer = [0u8; 1];
        if !pipe.read_exact(&mut answer) {
            return Err("no answer to the version query".to_string());
        }
        if !answer[0].is_ascii_digit() {
            return Err(format!("version answer {:#04x} is not a digit", answer[0]));
        }
        Ok(answer[0] - b'0')
    })
    .unwrap_or_else(|| Err(format!("pipe {} is not connectable", pipe_name(pid))))
}

pub fn identity(pid: u32) -> Result<String, String> {
    with_pipe(pid, |pipe| {
        if !pipe.write_all(&[b'I']) {
            return Err("write of the identity byte failed".to_string());
        }
        pipe.read_blob()
            .ok_or_else(|| "identity blob was truncated".to_string())
    })
    .unwrap_or_else(|| Err(format!("pipe {} is not connectable", pipe_name(pid))))
}

pub fn diagnostic(pid: u32) -> Result<String, String> {
    with_pipe(pid, |pipe| {
        if !pipe.write_all(&[b'D']) {
            return Err("write of the diagnostic byte failed".to_string());
        }
        pipe.read_blob()
            .ok_or_else(|| "diagnostic blob was truncated".to_string())
    })
    .unwrap_or_else(|| Err(format!("pipe {} is not connectable", pipe_name(pid))))
}

pub fn execute(pid: u32, source: &str) -> Result<(bool, String), String> {
    let payload = source.as_bytes();
    if payload.is_empty() || payload.len() > 10 * 1024 * 1024 {
        return Err("script size is outside 1..=10485760 bytes".to_string());
    }
    with_pipe(pid, |pipe| {
        let mut request = Vec::with_capacity(payload.len() + 5);
        request.push(b'X');
        request.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        request.extend_from_slice(payload);
        if !pipe.write_all(&request) {
            return Err("write of the execute request failed".to_string());
        }
        let mut status = [0u8; 1];
        if !pipe.read_exact(&mut status) {
            return Err("no status byte came back".to_string());
        }
        let diagnostic = pipe
            .read_blob()
            .ok_or_else(|| "diagnostic blob was truncated".to_string())?;
        Ok((status[0] == b'1', diagnostic))
    })
    .unwrap_or_else(|| Err(format!("pipe {} is not connectable", pipe_name(pid))))
}
