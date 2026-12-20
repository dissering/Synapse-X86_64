                                                                              
                                                  

use core::ffi::c_void;

use crate::types::*;

pub const PROCESS_COMMAND_LINE_INFORMATION: u32 = 60;
pub const STATUS_INFO_LENGTH_MISMATCH: i32 = 0xC000_0004u32 as i32;
pub const STATUS_BUFFER_TOO_SMALL: i32 = 0xC000_0023u32 as i32;

#[link(name = "ntdll")]
extern "system" {
    pub fn NtQueryInformationProcess(
        process: Handle,
        class: u32,
        buffer: *mut c_void,
        length: u32,
        returned: *mut u32,
    ) -> i32;
    pub fn RtlCaptureContext(context: *mut Context);
    pub fn RtlRestoreContext(context: *mut Context, record: *mut ExceptionRecord);
    pub fn RtlAddVectoredExceptionHandler(first: u32, handler: VectoredHandler) -> *mut c_void;
    pub fn RtlRemoveVectoredExceptionHandler(handle: *mut c_void) -> u32;
}

pub type VectoredHandler = unsafe extern "system" fn(pointers: *mut ExceptionPointers) -> i32;

                                                             
                                                                           
pub fn process_command_line(process: Handle) -> Option<String> {
    let mut size: u32 = 0x1000;
    for _ in 0..4 {
        let mut buffer: Vec<u8> = vec![0; size as usize];
        let mut returned: u32 = 0;
        let status = unsafe {
            NtQueryInformationProcess(
                process,
                PROCESS_COMMAND_LINE_INFORMATION,
                buffer.as_mut_ptr() as *mut c_void,
                size,
                &mut returned,
            )
        };
        if status == STATUS_INFO_LENGTH_MISMATCH || status == STATUS_BUFFER_TOO_SMALL {
            size = returned.max(size.saturating_mul(2));
            continue;
        }
        if status < 0 {
            return None;
        }
        let header = buffer.as_ptr() as *const UnicodeString;
        let string = unsafe { *header };
        if string.buffer.is_null() {
            return None;
        }
        let base = buffer.as_ptr() as usize;
        let length_bytes = string.length as usize;
        if length_bytes == 0 || length_bytes > buffer.len() {
            return None;
        }
        let offset = (string.buffer as usize).saturating_sub(base);
        if offset + length_bytes > buffer.len() {
            return None;
        }
        return Some(wide_ptr_to_string(
            string.buffer as *const u16,
            length_bytes / 2,
        ));
    }
    None
}
