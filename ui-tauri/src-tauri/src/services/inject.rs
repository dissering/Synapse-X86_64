#![cfg(windows)]

use std::path::Path;

use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::Win32::System::Memory::{
    VirtualAllocEx, VirtualFreeEx, MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_READWRITE,
};
use windows::Win32::System::Threading::{
    CreateRemoteThread, GetExitCodeThread, OpenProcess, WaitForSingleObject, INFINITE,
    PROCESS_CREATE_THREAD, PROCESS_QUERY_INFORMATION, PROCESS_VM_OPERATION, PROCESS_VM_READ,
    PROCESS_VM_WRITE,
};

pub fn inject_library(pid: u32, dll: &Path) -> Result<(), String> {
    let wide: Vec<u16> = {
        use std::os::windows::ffi::OsStrExt;
        dll.as_os_str().encode_wide().chain(std::iter::once(0)).collect()
    };
    let byte_length = wide.len() * std::mem::size_of::<u16>();
    unsafe {
        let process = OpenProcess(
            PROCESS_CREATE_THREAD
                | PROCESS_QUERY_INFORMATION
                | PROCESS_VM_OPERATION
                | PROCESS_VM_READ
                | PROCESS_VM_WRITE,
            false,
            pid,
        )
        .map_err(|error| format!("OpenProcess failed: {error}"))?;
        let result = (|| -> Result<(), String> {
            let kernel32 = GetModuleHandleW(windows::core::w!("kernel32.dll"))
                .map_err(|error| format!("kernel32.dll is unavailable: {error}"))?;
            let load_library = GetProcAddress(kernel32, windows::core::s!("LoadLibraryW"))
                .ok_or_else(|| "LoadLibraryW was not found".to_string())?;
            let remote = VirtualAllocEx(
                process,
                None,
                byte_length,
                MEM_COMMIT | MEM_RESERVE,
                PAGE_READWRITE,
            );
            if remote.is_null() {
                return Err("VirtualAllocEx failed".to_string());
            }
            let mut written = 0usize;
            let write = windows::Win32::System::Diagnostics::Debug::WriteProcessMemory(
                process,
                remote,
                wide.as_ptr() as *const _,
                byte_length,
                Some(&mut written),
            );
            if write.is_err() || written != byte_length {
                let _ = VirtualFreeEx(process, remote, 0, MEM_RELEASE);
                return Err("WriteProcessMemory failed".to_string());
            }
            let start: unsafe extern "system" fn(*mut std::ffi::c_void) -> u32 =
                std::mem::transmute(load_library);
            let thread = CreateRemoteThread(process, None, 0, Some(start), Some(remote), 0, None);
            let thread = match thread {
                Ok(thread) => thread,
                Err(error) => {
                    let _ = VirtualFreeEx(process, remote, 0, MEM_RELEASE);
                    return Err(format!("CreateRemoteThread failed: {error}"));
                }
            };
            WaitForSingleObject(thread, INFINITE);
            let mut exit_code = 0u32;
            let _ = GetExitCodeThread(thread, &mut exit_code);
            let _ = CloseHandle(thread);
            let _ = VirtualFreeEx(process, remote, 0, MEM_RELEASE);
            if exit_code == 0 {
                return Err("The executor DLL was mapped but LoadLibraryW returned null".to_string());
            }
            Ok(())
        })();
        let _ = CloseHandle(process);
        result
    }
}

/// The executor DLL ships beside the exe; there is no install or staging step.
pub fn executor_dll() -> Option<std::path::PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let path = exe.parent()?.join("synapse_x_executor.dll");
    path.is_file().then_some(path)
}

pub fn tag_for_dll(path: &Path) -> String {
    let stem = path.file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_default();
    if let Some(rest) = stem.strip_prefix("synapse_x_executor_") {
        rest.to_string()
    } else {
        "cpp".to_string()
    }
}
