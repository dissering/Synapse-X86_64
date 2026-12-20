                                                                              

use core::ffi::c_void;

pub type Bool = i32;
pub type Dword = u32;
pub type Handle = *mut c_void;
pub type Hmodule = *mut c_void;
pub type Lpvoid = *mut c_void;
pub type Lpcvoid = *const c_void;
pub type Farproc = *mut c_void;
pub type ThreadStart = unsafe extern "system" fn(Lpvoid) -> Dword;

pub const INVALID_HANDLE_VALUE: Handle = -1isize as Handle;

pub const ERROR_PIPE_CONNECTED: u32 = 535;
pub const ERROR_BROKEN_PIPE: u32 = 109;
pub const ERROR_SEM_TIMEOUT: u32 = 121;
pub const WAIT_OBJECT_0: u32 = 0;
pub const WAIT_TIMEOUT: u32 = 258;
pub const STILL_ACTIVE: u32 = 259;

pub const TH32CS_SNAPPROCESS: u32 = 0x0000_0002;
pub const TH32CS_SNAPMODULE: u32 = 0x0000_0008;
pub const TH32CS_SNAPMODULE32: u32 = 0x0000_0010;

pub const PROCESS_VM_OPERATION: u32 = 0x0000_0008;
pub const PROCESS_VM_READ: u32 = 0x0000_0010;
pub const PROCESS_VM_WRITE: u32 = 0x0000_0020;
pub const PROCESS_CREATE_THREAD: u32 = 0x0000_0002;
pub const PROCESS_QUERY_INFORMATION: u32 = 0x0000_0400;
pub const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x0000_1000;
pub const PROCESS_ALL_ACCESS: u32 = 0x001F_0FFF;

pub const MEM_COMMIT: u32 = 0x0000_1000;
pub const MEM_RESERVE: u32 = 0x0000_2000;
pub const MEM_RELEASE: u32 = 0x0000_8000;

pub const PAGE_NOACCESS: u32 = 0x01;
pub const PAGE_READONLY: u32 = 0x02;
pub const PAGE_READWRITE: u32 = 0x04;
pub const PAGE_WRITECOPY: u32 = 0x08;
pub const PAGE_EXECUTE: u32 = 0x10;
pub const PAGE_EXECUTE_READ: u32 = 0x20;
pub const PAGE_EXECUTE_READWRITE: u32 = 0x40;
pub const PAGE_GUARD: u32 = 0x100;

pub const PIPE_ACCESS_DUPLEX: u32 = 0x0000_0003;
pub const PIPE_TYPE_BYTE: u32 = 0x0000_0000;
pub const PIPE_READMODE_BYTE: u32 = 0x0000_0000;
pub const PIPE_WAIT: u32 = 0x0000_0000;
pub const PIPE_UNLIMITED_INSTANCES: u32 = 255;

pub const GENERIC_READ: u32 = 0x8000_0000;
pub const GENERIC_WRITE: u32 = 0x4000_0000;
pub const OPEN_EXISTING: u32 = 3;

pub const MAX_PATH: usize = 260;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct MemoryBasicInformation {
    pub base_address: *mut c_void,
    pub allocation_base: *mut c_void,
    pub allocation_protect: u32,
    pub partition_id: u16,
    pub reserved: u16,
    pub region_size: usize,
    pub state: u32,
    pub protect: u32,
    pub region_type: u32,
}

impl MemoryBasicInformation {
    pub fn zeroed() -> Self {
        unsafe { core::mem::zeroed() }
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SystemInfo {
    pub processor_architecture: u16,
    pub reserved: u16,
    pub page_size: u32,
    pub minimum_application_address: *mut c_void,
    pub maximum_application_address: *mut c_void,
    pub active_processor_mask: usize,
    pub number_of_processors: u32,
    pub processor_type: u32,
    pub allocation_granularity: u32,
    pub processor_level: u16,
    pub processor_revision: u16,
}

impl SystemInfo {
    pub fn zeroed() -> Self {
        unsafe { core::mem::zeroed() }
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct ProcessEntry32W {
    pub size: u32,
    pub usage: u32,
    pub process_id: u32,
    pub default_heap_id: usize,
    pub module_id: u32,
    pub thread_count: u32,
    pub parent_process_id: u32,
    pub priority_class_base: i32,
    pub flags: u32,
    pub exe_file: [u16; MAX_PATH],
}

impl ProcessEntry32W {
    pub fn zeroed() -> Self {
        let mut value: Self = unsafe { core::mem::zeroed() };
        value.size = core::mem::size_of::<Self>() as u32;
        value
    }

    pub fn exe_name(&self) -> String {
        wide_to_string(&self.exe_file)
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct ModuleEntry32W {
    pub size: u32,
    pub module_id: u32,
    pub process_id: u32,
    pub global_usage: u32,
    pub process_usage: u32,
    pub base_address: *mut u8,
    pub base_size: u32,
    pub module_handle: Hmodule,
    pub module_name: [u16; 256],
    pub exe_path: [u16; MAX_PATH],
}

impl ModuleEntry32W {
    pub fn zeroed() -> Self {
        let mut value: Self = unsafe { core::mem::zeroed() };
        value.size = core::mem::size_of::<Self>() as u32;
        value
    }

    pub fn name(&self) -> String {
        wide_to_string(&self.module_name)
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct UnicodeString {
    pub length: u16,
    pub maximum_length: u16,
    pub buffer: *mut u16,
}

#[repr(C)]
pub struct ExceptionRecord {
    pub code: u32,
    pub flags: u32,
    pub record: *mut ExceptionRecord,
    pub address: *mut c_void,
    pub number_parameters: u32,
    pub alignment: u32,
    pub information: [usize; 15],
}

                                                                                
#[repr(C, align(16))]
pub struct Context {
    pub words: [u64; 154],
}

impl Context {
    pub fn zeroed() -> Self {
        Self { words: [0; 154] }
    }
}

#[repr(C)]
pub struct ExceptionPointers {
    pub exception_record: *mut ExceptionRecord,
    pub context_record: *mut Context,
}

pub fn string_to_wide(value: &str) -> Vec<u16> {
    let mut buffer: Vec<u16> = value.encode_utf16().collect();
    buffer.push(0);
    buffer
}

pub fn wide_to_string(buffer: &[u16]) -> String {
    let end = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..end])
}

pub fn wide_ptr_to_string(ptr: *const u16, length_units: usize) -> String {
    if ptr.is_null() || length_units == 0 {
        return String::new();
    }
    let slice = unsafe { core::slice::from_raw_parts(ptr, length_units) };
    String::from_utf16_lossy(slice)
}
