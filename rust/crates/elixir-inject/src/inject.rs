                                               
   
                                                                                
                                                                                
                                                      

use std::path::Path;

use elixir_win::k32;
use elixir_win::types::*;

use crate::log;

pub struct InjectionReport {
    pub module_base: usize,
    pub kernel32_local: usize,
    pub kernel32_remote: usize,
    pub load_library_address: usize,
    pub path_bytes: usize,
}

pub fn inject(pid: u32, dll: &Path) -> Result<InjectionReport, String> {
    if !dll.is_file() {
        return Err(format!("payload not found: {}", dll.display()));
    }
    let full = std::fs::canonicalize(dll)
        .map_err(|error| format!("cannot resolve {}: {error}", dll.display()))?;
    let path_text = full
        .to_str()
        .ok_or("payload path is not valid UTF-16")?
        .to_string();
    log::step(&format!("injecting {path_text} into pid {pid}"));

    let minimal = PROCESS_CREATE_THREAD
        | PROCESS_VM_OPERATION
        | PROCESS_VM_WRITE
        | PROCESS_VM_READ
        | PROCESS_QUERY_INFORMATION;
    let process = k32::OwnedHandle::new(unsafe { k32::OpenProcess(minimal, 0, pid) })
        .or_else(|| {
            log::warn(&format!(
                "OpenProcess minimal rights failed ({}), retrying with PROCESS_ALL_ACCESS",
                k32::last_error()
            ));
            k32::OwnedHandle::new(unsafe { k32::OpenProcess(PROCESS_ALL_ACCESS, 0, pid) })
        })
        .ok_or_else(|| format!("OpenProcess failed ({})", k32::last_error()))?;
    log::ok(&format!("OpenProcess ok (pid {pid})"));

    let path_wide = string_to_wide(&path_text);
    let mut path_bytes = Vec::with_capacity(path_wide.len() * 2);
    for unit in &path_wide {
        path_bytes.extend_from_slice(&unit.to_le_bytes());
    }
    log::info(&format!(
        "remote path buffer {} bytes ({} UTF-16 units)",
        path_bytes.len(),
        path_wide.len()
    ));

    let allocation = unsafe {
        k32::VirtualAllocEx(
            process.raw(),
            core::ptr::null_mut(),
            path_bytes.len(),
            MEM_COMMIT | MEM_RESERVE,
            PAGE_READWRITE,
        )
    };
    if allocation.is_null() {
        return Err(format!("VirtualAllocEx failed ({})", k32::last_error()));
    }
    log::ok(&format!("VirtualAllocEx at {allocation:p}"));

    if !unsafe {
        let mut written = 0usize;
        k32::WriteProcessMemory(
            process.raw(),
            allocation,
            path_bytes.as_ptr() as Lpcvoid,
            path_bytes.len(),
            &mut written,
        ) != 0
            && written == path_bytes.len()
    } {
        unsafe {
            k32::VirtualFreeEx(process.raw(), allocation, 0, MEM_RELEASE);
        }
        return Err(format!("WriteProcessMemory failed ({})", k32::last_error()));
    }
    log::ok("WriteProcessMemory ok");

    let kernel32_local = k32::module_base("kernel32.dll");
    if kernel32_local.is_null() {
        return Err("local kernel32.dll not found".to_string());
    }
    let load_library = k32::proc_address(kernel32_local, "LoadLibraryW");
    if load_library.is_null() {
        return Err("LoadLibraryW not resolvable".to_string());
    }
    let local_owner = k32::local_module_containing(
        load_library as usize,
        unsafe { k32::GetCurrentProcessId() },
    )
    .ok_or("the module owning LoadLibraryW was not found in this process")?;
    let owner_name = local_owner.name();
    let local_base = local_owner.base_address as usize;
    let remote_base = k32::remote_module_base(pid, &owner_name).ok_or_else(|| {
        format!("target pid {pid} does not have {owner_name} loaded")
    })?;
    let offset = load_library as usize - local_base;
    let remote_load = remote_base + offset;
    log::info(&format!(
        "LoadLibraryW: local {owner_name} {local_base:#x} + {offset:#x} -> remote base {remote_base:#x} = {remote_load:#x}"
    ));

    let thread = unsafe {
        k32::CreateRemoteThread(
            process.raw(),
            core::ptr::null_mut(),
            0,
            core::mem::transmute::<usize, ThreadStart>(remote_load),
            allocation,
            0,
            core::ptr::null_mut(),
        )
    };
    if thread.is_null() {
        unsafe {
            k32::VirtualFreeEx(process.raw(), allocation, 0, MEM_RELEASE);
        }
        return Err(format!("CreateRemoteThread failed ({})", k32::last_error()));
    }
    let thread = k32::OwnedHandle::new(thread).expect("thread handle");
    log::ok("CreateRemoteThread started");

    let wait = unsafe { k32::WaitForSingleObject(thread.raw(), 15000) };
    if wait != WAIT_OBJECT_0 {
        unsafe {
            k32::VirtualFreeEx(process.raw(), allocation, 0, MEM_RELEASE);
        }
        return Err(format!(
            "the loader call did not finish in 15 s (wait status {wait})"
        ));
    }

    let mut exit_code: Dword = 0;
    if unsafe { k32::GetExitCodeThread(thread.raw(), &mut exit_code) } == 0 {
        unsafe {
            k32::VirtualFreeEx(process.raw(), allocation, 0, MEM_RELEASE);
        }
        return Err(format!("GetExitCodeThread failed ({})", k32::last_error()));
    }
    log::info(&format!("loader thread exit code {exit_code:#x}"));

    unsafe {
        k32::VirtualFreeEx(process.raw(), allocation, 0, MEM_RELEASE);
    }

    if exit_code == 0 {
        return Err(
            "LoadLibraryW returned NULL: the payload failed to load in the target (wrong \
             architecture, missing dependency, or blocked by the process)"
                .to_string(),
        );
    }

    Ok(InjectionReport {
        module_base: exit_code as usize,
        kernel32_local: local_base,
        kernel32_remote: remote_base,
        load_library_address: remote_load,
        path_bytes: path_bytes.len(),
    })
}
