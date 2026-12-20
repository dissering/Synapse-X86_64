                                                                                     

use core::ffi::c_void;

use crate::types::*;

#[link(name = "kernel32")]
extern "system" {
    pub fn GetLastError() -> Dword;
    pub fn GetCurrentProcess() -> Handle;
    pub fn GetCurrentProcessId() -> Dword;
    pub fn CloseHandle(handle: Handle) -> Bool;

    pub fn OpenProcess(access: Dword, inherit: Bool, pid: Dword) -> Handle;

    pub fn VirtualAlloc(address: Lpvoid, size: usize, kind: Dword, protect: Dword) -> Lpvoid;
    pub fn VirtualAllocEx(process: Handle, address: Lpvoid, size: usize, kind: Dword, protect: Dword)
        -> Lpvoid;
    pub fn VirtualFree(address: Lpvoid, size: usize, kind: Dword) -> Bool;
    pub fn VirtualFreeEx(process: Handle, address: Lpvoid, size: usize, kind: Dword) -> Bool;
    pub fn VirtualProtect(address: Lpvoid, size: usize, new: Dword, old: *mut Dword) -> Bool;
    pub fn FlushInstructionCache(process: Handle, address: Lpcvoid, size: usize) -> Bool;
    pub fn VirtualQuery(
        address: Lpcvoid,
        info: *mut MemoryBasicInformation,
        length: usize,
    ) -> usize;
    pub fn VirtualQueryEx(
        process: Handle,
        address: Lpcvoid,
        info: *mut MemoryBasicInformation,
        length: usize,
    ) -> usize;
    pub fn ReadProcessMemory(
        process: Handle,
        address: Lpcvoid,
        buffer: Lpvoid,
        size: usize,
        read: *mut usize,
    ) -> Bool;
    pub fn WriteProcessMemory(
        process: Handle,
        address: Lpvoid,
        buffer: Lpcvoid,
        size: usize,
        written: *mut usize,
    ) -> Bool;

    pub fn GetSystemInfo(info: *mut SystemInfo);

    pub fn CreateThread(
        attributes: Lpvoid,
        stack_size: usize,
        start: ThreadStart,
        parameter: Lpvoid,
        flags: Dword,
        thread_id: *mut Dword,
    ) -> Handle;
    pub fn CreateRemoteThread(
        process: Handle,
        attributes: Lpvoid,
        stack_size: usize,
        start: ThreadStart,
        parameter: Lpvoid,
        flags: Dword,
        thread_id: *mut Dword,
    ) -> Handle;
    pub fn WaitForSingleObject(handle: Handle, milliseconds: Dword) -> Dword;
    pub fn GetExitCodeThread(handle: Handle, code: *mut Dword) -> Bool;
    pub fn GetTickCount64() -> u64;
    pub fn Sleep(milliseconds: Dword);

    pub fn GetModuleHandleA(name: *const u8) -> Hmodule;
    pub fn GetModuleHandleW(name: *const u16) -> Hmodule;
    pub fn GetProcAddress(module: Hmodule, name: *const u8) -> Farproc;
    pub fn GetModuleFileNameW(module: Hmodule, name: *mut u16, size: Dword) -> Dword;
    pub fn DisableThreadLibraryCalls(module: Hmodule) -> Bool;
    pub fn FreeLibraryAndExitThread(module: Hmodule, code: Dword) -> !;

    pub fn CreateNamedPipeW(
        name: *const u16,
        open_mode: Dword,
        pipe_mode: Dword,
        max_instances: Dword,
        out_buffer: Dword,
        in_buffer: Dword,
        default_timeout: Dword,
        attributes: Lpvoid,
    ) -> Handle;
    pub fn ConnectNamedPipe(pipe: Handle, overlapped: Lpvoid) -> Bool;
    pub fn DisconnectNamedPipe(pipe: Handle) -> Bool;
    pub fn ReadFile(
        handle: Handle,
        buffer: Lpvoid,
        to_read: Dword,
        read: *mut Dword,
        overlapped: Lpvoid,
    ) -> Bool;
    pub fn WriteFile(
        handle: Handle,
        buffer: Lpcvoid,
        to_write: Dword,
        written: *mut Dword,
        overlapped: Lpvoid,
    ) -> Bool;
    pub fn FlushFileBuffers(handle: Handle) -> Bool;
    pub fn CreateFileW(
        name: *const u16,
        access: Dword,
        share: Dword,
        attributes: Lpvoid,
        disposition: Dword,
        flags: Dword,
        template: Handle,
    ) -> Handle;

    pub fn CreateToolhelp32Snapshot(flags: Dword, pid: Dword) -> Handle;
    pub fn Process32FirstW(snapshot: Handle, entry: *mut ProcessEntry32W) -> Bool;
    pub fn Process32NextW(snapshot: Handle, entry: *mut ProcessEntry32W) -> Bool;
    pub fn Module32FirstW(snapshot: Handle, entry: *mut ModuleEntry32W) -> Bool;
    pub fn Module32NextW(snapshot: Handle, entry: *mut ModuleEntry32W) -> Bool;
    pub fn ProcessIdToSessionId(pid: Dword, session: *mut Dword) -> Bool;
}

                                                            
pub struct OwnedHandle(pub Handle);

impl OwnedHandle {
    pub fn new(raw: Handle) -> Option<Self> {
        if raw.is_null() || raw == INVALID_HANDLE_VALUE {
            None
        } else {
            Some(Self(raw))
        }
    }

    pub fn raw(&self) -> Handle {
        self.0
    }

    pub fn is_valid(&self) -> bool {
        !self.0.is_null() && self.0 != INVALID_HANDLE_VALUE
    }
}

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        if self.is_valid() {
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
}

pub fn last_error() -> u32 {
    unsafe { GetLastError() }
}

pub fn process_id() -> u32 {
    unsafe { GetCurrentProcessId() }
}

pub fn pseudo_handle() -> Handle {
    unsafe { GetCurrentProcess() }
}

                                                                                
                                                                                      
pub fn read_memory(address: usize, out: &mut [u8]) -> bool {
    crate::guard::read_local_memory(address, out)
}

pub fn write_memory(address: usize, data: &[u8]) -> bool {
    crate::guard::write_local_memory(address, data)
}

pub fn region_readable(address: usize) -> bool {
    let mut probe = [0u8; 1];
    if crate::guard::read_local_memory(address, &mut probe) {
        return true;
    }
    let mut info = MemoryBasicInformation::zeroed();
    let written = unsafe {
        VirtualQuery(
            address as Lpcvoid,
            &mut info,
            core::mem::size_of::<MemoryBasicInformation>(),
        )
    };
    written != 0 && info.state == MEM_COMMIT
        && info.protect & (PAGE_NOACCESS | PAGE_GUARD) == 0
}

                                                                             
pub fn read_memory_in(process: Handle, address: usize, out: &mut [u8]) -> bool {
    if process.is_null() || address == 0 || out.is_empty() {
        return false;
    }
    let mut done: usize = 0;
    let ok = unsafe {
        ReadProcessMemory(
            process,
            address as Lpcvoid,
            out.as_mut_ptr() as Lpvoid,
            out.len(),
            &mut done,
        )
    };
    ok != 0 && done == out.len()
}

pub fn write_memory_in(process: Handle, address: usize, data: &[u8]) -> bool {
    if process.is_null() || address == 0 || data.is_empty() {
        return false;
    }
    let mut done: usize = 0;
    let ok = unsafe {
        WriteProcessMemory(
            process,
            address as Lpvoid,
            data.as_ptr() as Lpcvoid,
            data.len(),
            &mut done,
        )
    };
    ok != 0 && done == data.len()
}

pub fn region_readable_in(process: Handle, address: usize) -> bool {
    let mut info = MemoryBasicInformation::zeroed();
    let written = unsafe {
        VirtualQueryEx(
            process,
            address as Lpcvoid,
            &mut info,
            core::mem::size_of::<MemoryBasicInformation>(),
        )
    };
    if written == 0 || info.state != MEM_COMMIT {
        return false;
    }
    info.protect & PAGE_NOACCESS == 0 && info.protect & PAGE_GUARD == 0
}

                                                              
pub fn query_region_in(process: Handle, address: usize) -> Option<MemoryBasicInformation> {
    let mut info = MemoryBasicInformation::zeroed();
    let written = unsafe {
        VirtualQueryEx(
            process,
            address as Lpcvoid,
            &mut info,
            core::mem::size_of::<MemoryBasicInformation>(),
        )
    };
    if written == 0 {
        None
    } else {
        Some(info)
    }
}

                                                                 
pub fn alloc_exec(code: &[u8]) -> Option<usize> {
    if code.is_empty() {
        return None;
    }
    let raw = unsafe {
        VirtualAlloc(
            core::ptr::null_mut(),
            0x1000,
            MEM_COMMIT | MEM_RESERVE,
            PAGE_EXECUTE_READWRITE,
        )
    };
    if raw.is_null() {
        return None;
    }
    let base = raw as usize;
    if !write_memory(base, code) {
        unsafe {
            VirtualFree(raw, 0, MEM_RELEASE);
        }
        return None;
    }
    Some(base)
}

pub fn module_base(name: &str) -> Hmodule {
    let wide = string_to_wide(name);
    unsafe { GetModuleHandleW(wide.as_ptr()) }
}

pub fn proc_address(module: Hmodule, name: &str) -> Farproc {
    let mut bytes = name.as_bytes().to_vec();
    bytes.push(0);
    unsafe { GetProcAddress(module, bytes.as_ptr()) }
}

pub fn local_module_containing(address: usize, pid: u32) -> Option<ModuleEntry32W> {
    let snapshot = OwnedHandle::new(unsafe {
        CreateToolhelp32Snapshot(TH32CS_SNAPMODULE | TH32CS_SNAPMODULE32, pid)
    })?;
    let mut entry = ModuleEntry32W::zeroed();
    if unsafe { Module32FirstW(snapshot.raw(), &mut entry) } == 0 {
        return None;
    }
    loop {
        let base = entry.base_address as usize;
        let size = entry.base_size as usize;
        if address >= base && address < base.saturating_add(size) {
            return Some(entry);
        }
        if unsafe { Module32NextW(snapshot.raw(), &mut entry) } == 0 {
            return None;
        }
    }
}

pub fn remote_module_base(pid: u32, module_name: &str) -> Option<usize> {
    let snapshot = OwnedHandle::new(unsafe {
        CreateToolhelp32Snapshot(TH32CS_SNAPMODULE | TH32CS_SNAPMODULE32, pid)
    })?;
    let mut entry = ModuleEntry32W::zeroed();
    if unsafe { Module32FirstW(snapshot.raw(), &mut entry) } == 0 {
        return None;
    }
    loop {
        if entry.name().eq_ignore_ascii_case(module_name) {
            return Some(entry.base_address as usize);
        }
        if unsafe { Module32NextW(snapshot.raw(), &mut entry) } == 0 {
            return None;
        }
    }
}

pub fn contains_module(pid: u32, module_name: &str) -> Option<usize> {
    remote_module_base(pid, module_name)
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct ProcessMemoryCounters {
    pub cb: Dword,
    pub page_fault_count: Dword,
    pub peak_working_set_size: usize,
    pub working_set_size: usize,
    pub quota_peak_paged_pool_usage: usize,
    pub quota_paged_pool_usage: usize,
    pub quota_peak_non_paged_pool_usage: usize,
    pub quota_non_paged_pool_usage: usize,
    pub pagefile_usage: usize,
    pub peak_pagefile_usage: usize,
}

impl ProcessMemoryCounters {
    pub fn zeroed() -> Self {
        let mut value: Self = unsafe { core::mem::zeroed() };
        value.cb = core::mem::size_of::<Self>() as Dword;
        value
    }
}

#[allow(dead_code)]
pub fn unused(_: *mut c_void) {}
