//! Optional Windows process attachment for the bridge's real-instance side.
//!
//! Outside Windows this compiles to a closed backend that reports attach
//! failures as values; standalone mode never calls it.

use crate::error::{Error, Result};

/// Handle to an attached process.
#[derive(Debug, Default)]
pub struct ProcessMemory {
    handle: usize,
    pid: u32,
}

impl ProcessMemory {
    /// Closed process memory.
    pub fn new() -> Self {
        Self::default()
    }

    /// Attach to `pid`.
    pub fn attach(&mut self, pid: u32) -> Result<()> {
        self.detach();
        if pid == 0 {
            return Err(Error::new("process id must be non-zero"));
        }
        #[cfg(windows)]
        {
            // SAFETY: plain Win32 call with no borrowed memory.
            let handle = unsafe { win::OpenProcess(win::PROCESS_ACCESS, 0, pid) };
            if handle.is_null() {
                let code = unsafe { win::GetLastError() };
                return Err(Error::new(format!(
                    "OpenProcess({pid}) failed: {}",
                    win::windows_error(code)
                )));
            }
            self.handle = handle as usize;
            self.pid = pid;
            Ok(())
        }
        #[cfg(not(windows))]
        {
            Err(Error::new(
                "process attachment is only available on Windows (_WIN32)",
            ))
        }
    }

    /// Detach from the process, if attached.
    pub fn detach(&mut self) {
        #[cfg(windows)]
        if self.handle != 0 {
            // SAFETY: the handle was returned by OpenProcess and is closed once.
            unsafe { win::CloseHandle(self.handle as win::Handle) };
        }
        self.handle = 0;
        self.pid = 0;
    }

    /// True while a process is attached.
    pub fn is_attached(&self) -> bool {
        self.handle != 0
    }

    /// Attached process id.
    pub fn process_id(&self) -> u32 {
        self.pid
    }

    /// Read `buffer.len()` bytes at `address`.
    pub fn read(&self, address: usize, buffer: &mut [u8]) -> bool {
        if address == 0 || buffer.is_empty() {
            return false;
        }
        #[cfg(windows)]
        {
            if self.handle == 0 {
                return false;
            }
            let mut bytes_read = 0usize;
            // SAFETY: the destination slice is valid for its length and the
            // source is an address the caller vouches for.
            let ok = unsafe {
                win::ReadProcessMemory(
                    self.handle as win::Handle,
                    address as *const std::ffi::c_void,
                    buffer.as_mut_ptr().cast(),
                    buffer.len(),
                    &mut bytes_read,
                )
            };
            ok != 0 && bytes_read == buffer.len()
        }
        #[cfg(not(windows))]
        {
            let _ = address;
            false
        }
    }

    /// Write `buffer` at `address`.
    pub fn write(&self, address: usize, buffer: &[u8]) -> bool {
        if address == 0 || buffer.is_empty() {
            return false;
        }
        #[cfg(windows)]
        {
            if self.handle == 0 {
                return false;
            }
            let mut bytes_written = 0usize;
            // SAFETY: the source slice is valid for its length and the
            // destination is an address the caller vouches for.
            let ok = unsafe {
                win::WriteProcessMemory(
                    self.handle as win::Handle,
                    address as *mut std::ffi::c_void,
                    buffer.as_ptr().cast(),
                    buffer.len(),
                    &mut bytes_written,
                )
            };
            ok != 0 && bytes_written == buffer.len()
        }
        #[cfg(not(windows))]
        {
            let _ = address;
            false
        }
    }

    /// True when both ends of `[address, address + size)` are readable.
    pub fn is_readable(&self, address: usize, size: usize) -> bool {
        if address == 0 || size == 0 {
            return false;
        }
        let mut probe = 0u8;
        let head = std::slice::from_mut(&mut probe);
        if !self.read(address, head) {
            return false;
        }
        if size == 1 {
            return true;
        }
        let tail = address.wrapping_add(size - 1);
        self.read(tail, head)
    }

    /// Read a plain-old-data value from the process.
    ///
    /// The caller must pick `T` whose every bit pattern is valid; the pinned
    /// layout structs are plain integer/float/byte aggregates.
    pub fn read_struct<T: Copy>(&self, address: usize) -> Option<T> {
        let size = std::mem::size_of::<T>();
        if size == 0 {
            return None;
        }
        let mut out = std::mem::MaybeUninit::<T>::uninit();
        // SAFETY: the buffer covers the whole uninitialised value and is only
        // read after a successful full read.
        let buffer = unsafe { std::slice::from_raw_parts_mut(out.as_mut_ptr().cast::<u8>(), size) };
        if !self.read(address, buffer) {
            return None;
        }
        // SAFETY: every byte was written by the process read above.
        Some(unsafe { out.assume_init() })
    }

    /// Write a plain-old-data value into the process.
    pub fn write_struct<T: Copy>(&self, address: usize, value: &T) -> bool {
        let size = std::mem::size_of::<T>();
        if size == 0 {
            return false;
        }
        // SAFETY: `value` is a live reference to at least `size` bytes.
        let bytes = unsafe { std::slice::from_raw_parts((value as *const T).cast::<u8>(), size) };
        self.write(address, bytes)
    }

    /// Find a loaded module by case-insensitive base name or full path.
    pub fn find_module_base(&self, module_name: &str) -> Result<usize> {
        #[cfg(windows)]
        {
            if self.handle == 0 {
                return Err(Error::new("process is not attached"));
            }
            if module_name.is_empty() {
                return Err(Error::new("module name is empty"));
            }
            let wanted = module_name.to_ascii_lowercase();
            let mut modules = vec![std::ptr::null_mut(); 1024];
            let mut needed = 0u32;
            // SAFETY: the module buffer is sized and the process handle is live.
            let ok = unsafe {
                win::K32EnumProcessModulesEx(
                    self.handle as win::Handle,
                    modules.as_mut_ptr(),
                    (modules.len() * std::mem::size_of::<win::Handle>()) as u32,
                    &mut needed,
                    win::LIST_MODULES_ALL,
                )
            };
            if ok == 0 {
                // SAFETY: plain Win32 call.
                let code = unsafe { win::GetLastError() };
                return Err(Error::new(format!(
                    "EnumProcessModulesEx failed: {}",
                    win::windows_error(code)
                )));
            }
            let count = (needed as usize / std::mem::size_of::<win::Handle>()).min(modules.len());
            for module in modules.into_iter().take(count) {
                let mut name = [0u16; 256];
                let mut path = [0u16; 260];
                // SAFETY: buffers are sized and the handle is live.
                let name_len = unsafe {
                    win::K32GetModuleBaseNameW(
                        self.handle as win::Handle,
                        module,
                        name.as_mut_ptr(),
                        name.len() as u32,
                    )
                };
                // SAFETY: same contract as above.
                let path_len = unsafe {
                    win::K32GetModuleFileNameExW(
                        self.handle as win::Handle,
                        module,
                        path.as_mut_ptr(),
                        path.len() as u32,
                    )
                };
                let name_text =
                    String::from_utf16_lossy(&name[..name_len as usize]).to_ascii_lowercase();
                let path_text =
                    String::from_utf16_lossy(&path[..path_len as usize]).to_ascii_lowercase();
                let base_name = path_text
                    .rsplit(['\\', '/'])
                    .next()
                    .unwrap_or(path_text.as_str());
                if wanted == name_text || wanted == path_text || wanted == base_name {
                    return Ok(module as usize);
                }
            }
            Err(Error::new(format!(
                "module '{module_name}' is not loaded in process {}",
                self.pid
            )))
        }
        #[cfg(not(windows))]
        {
            let _ = module_name;
            Err(Error::new(
                "process attachment is only available on Windows (_WIN32)",
            ))
        }
    }
}

impl Drop for ProcessMemory {
    fn drop(&mut self) {
        self.detach();
    }
}

#[cfg(windows)]
mod win {
    use std::ffi::c_void;

    pub type Handle = *mut c_void;

    pub const PROCESS_ACCESS: u32 = 0x0010 | 0x0020 | 0x0008 | 0x0400; // VM_READ | VM_WRITE | VM_OPERATION | QUERY_INFORMATION
    pub const LIST_MODULES_ALL: u32 = 0x03;
    const FORMAT_MESSAGE_ALLOCATE_BUFFER: u32 = 0x100;
    const FORMAT_MESSAGE_FROM_SYSTEM: u32 = 0x1000;
    const FORMAT_MESSAGE_IGNORE_INSERTS: u32 = 0x800;

    extern "system" {
        pub fn OpenProcess(
            dw_desired_access: u32,
            b_inherit_handle: i32,
            dw_process_id: u32,
        ) -> Handle;
        pub fn CloseHandle(h_object: Handle) -> i32;
        pub fn ReadProcessMemory(
            h_process: Handle,
            lp_base_address: *const c_void,
            lp_buffer: *mut c_void,
            n_size: usize,
            lp_number_of_bytes_read: *mut usize,
        ) -> i32;
        pub fn WriteProcessMemory(
            h_process: Handle,
            lp_base_address: *mut c_void,
            lp_buffer: *const c_void,
            n_size: usize,
            lp_number_of_bytes_written: *mut usize,
        ) -> i32;
        pub fn GetLastError() -> u32;
        pub fn FormatMessageA(
            dw_flags: u32,
            lp_source: *const c_void,
            dw_message_id: u32,
            dw_language_id: u32,
            lp_buffer: *mut u8,
            n_size: u32,
            arguments: *const *const i8,
        ) -> u32;
        pub fn LocalFree(h_mem: *mut c_void) -> *mut c_void;
        pub fn K32EnumProcessModulesEx(
            h_process: Handle,
            lph_module: *mut Handle,
            cb: u32,
            lpcb_needed: *mut u32,
            dw_filter_flag: u32,
        ) -> i32;
        pub fn K32GetModuleBaseNameW(
            h_process: Handle,
            h_module: Handle,
            lp_base_name: *mut u16,
            n_size: u32,
        ) -> u32;
        pub fn K32GetModuleFileNameExW(
            h_process: Handle,
            h_module: Handle,
            lp_filename: *mut u16,
            n_size: u32,
        ) -> u32;
    }

    pub fn windows_error(code: u32) -> String {
        let mut buffer: *mut u8 = std::ptr::null_mut();
        // SAFETY: FormatMessageA allocates the buffer when asked; the pointer
        // is freed below.
        let length = unsafe {
            FormatMessageA(
                FORMAT_MESSAGE_ALLOCATE_BUFFER
                    | FORMAT_MESSAGE_FROM_SYSTEM
                    | FORMAT_MESSAGE_IGNORE_INSERTS,
                std::ptr::null(),
                code,
                0,
                (&mut buffer) as *mut *mut u8 as *mut u8,
                0,
                std::ptr::null(),
            )
        };
        let mut text = if length != 0 && !buffer.is_null() {
            // SAFETY: FormatMessageA wrote `length` initialised bytes.
            let bytes = unsafe { std::slice::from_raw_parts(buffer, length as usize) };
            String::from_utf8_lossy(bytes).into_owned()
        } else {
            format!("win32 error {code}")
        };
        if !buffer.is_null() {
            // SAFETY: the buffer came from FormatMessageA's LocalAlloc.
            unsafe { LocalFree(buffer.cast()) };
        }
        while text.ends_with(['\r', '\n', ' ']) {
            text.pop();
        }
        text
    }
}
