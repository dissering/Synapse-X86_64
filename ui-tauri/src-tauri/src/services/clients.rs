#![cfg(windows)]

use std::collections::{HashMap, HashSet};
use std::mem::size_of;

use windows::core::BOOL;
use windows::Win32::Foundation::{CloseHandle, FILETIME, HANDLE, HWND, LPARAM};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
use windows::Win32::System::Threading::{
    GetProcessTimes, OpenProcess, TerminateProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClassNameW, GetWindowThreadProcessId,
};

use crate::models::RuntimeProcess;

pub const GAME_WINDOW_CLASS: &str = "ElixirGameWindow";
pub const LAUNCHER_WINDOW_CLASS: &str = "ElixirLauncherWindow";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProcessIdentity {
    pub start_filetime: u64,
}

fn filetime_value(time: FILETIME) -> u64 {
    ((time.dwHighDateTime as u64) << 32) | time.dwLowDateTime as u64
}

pub fn filetime_to_rfc3339(value: u64) -> String {
    let unix_seconds = (value / 10_000_000) as i64 - 11_644_473_600;
    chrono::DateTime::from_timestamp(unix_seconds, 0)
        .map(|date| date.to_rfc3339())
        .unwrap_or_default()
}

fn process_identity(handle: HANDLE) -> Option<ProcessIdentity> {
    let mut creation = FILETIME::default();
    let mut exit = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    unsafe { GetProcessTimes(handle, &mut creation, &mut exit, &mut kernel, &mut user) }.ok()?;
    Some(ProcessIdentity {
        start_filetime: filetime_value(creation),
    })
}

pub fn identity_for_pid(pid: u32) -> Option<ProcessIdentity> {
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let identity = process_identity(handle);
        let _ = CloseHandle(handle);
        identity
    }
}

fn working_set(handle: HANDLE) -> u64 {
    let mut counters = PROCESS_MEMORY_COUNTERS {
        cb: size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
        ..Default::default()
    };
    unsafe { K32GetProcessMemoryInfo(handle, &mut counters, counters.cb) }.as_bool();
    counters.WorkingSetSize as u64
}

fn exe_names() -> HashMap<u32, String> {
    let mut names = HashMap::new();
    unsafe {
        let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return names;
        };
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        if Process32FirstW(snapshot, &mut entry).is_ok() {
            loop {
                let end = entry.szExeFile.iter().position(|c| *c == 0).unwrap_or(entry.szExeFile.len());
                let name = String::from_utf16_lossy(&entry.szExeFile[..end]);
                names.insert(entry.th32ProcessID, name);
                if Process32NextW(snapshot, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snapshot);
    }
    names
}

fn window_classes_by_pid() -> HashMap<u32, HashSet<String>> {
    unsafe extern "system" fn callback(window: HWND, parameter: LPARAM) -> BOOL {
        let classes = &mut *(parameter.0 as *mut HashMap<u32, HashSet<String>>);
        let mut pid = 0u32;
        GetWindowThreadProcessId(window, Some(&mut pid));
        if pid != 0 {
            let mut buffer = [0u16; 256];
            let length = GetClassNameW(window, &mut buffer);
            if length > 0 {
                let name = String::from_utf16_lossy(&buffer[..length as usize]);
                classes.entry(pid).or_default().insert(name);
            }
        }
        true.into()
    }

    let mut classes: HashMap<u32, HashSet<String>> = HashMap::new();
    unsafe {
        let _ = EnumWindows(Some(callback), LPARAM(&mut classes as *mut _ as isize));
    }
    classes
}

fn is_runtime_process_name(name: &str) -> bool {
    name.eq_ignore_ascii_case("ElixirGameClient.exe")
        || name.eq_ignore_ascii_case("Elixir.exe")
        || name.eq_ignore_ascii_case("elixir-runtime.exe")
}

/// Mirrors ExecutorBackendService.DiscoverRuntimes.
pub fn discover_runtimes() -> Vec<RuntimeProcess> {
    let names = exe_names();
    let windows = window_classes_by_pid();
    let mut found = Vec::new();
    for (pid, name) in names {
        if !is_runtime_process_name(&name) {
            continue;
        }
        let Some(classes) = windows.get(&pid) else {
            continue;
        };
        if !classes.contains(GAME_WINDOW_CLASS) || classes.contains(LAUNCHER_WINDOW_CLASS) {
            continue;
        }
        unsafe {
            let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
                continue;
            };
            if let Some(identity) = process_identity(handle) {
                found.push(RuntimeProcess {
                    pid,
                    start_time_utc: filetime_to_rfc3339(identity.start_filetime),
                    working_set_bytes: working_set(handle),
                });
            }
            let _ = CloseHandle(handle);
        }
    }
    found.sort_by_key(|process| process.pid);
    found
}

pub fn game_window_for_pid(pid: u32) -> Option<HWND> {
    struct Search {
        pid: u32,
        found: Option<HWND>,
    }
    unsafe extern "system" fn callback(window: HWND, parameter: LPARAM) -> BOOL {
        let search = &mut *(parameter.0 as *mut Search);
        let mut window_pid = 0u32;
        GetWindowThreadProcessId(window, Some(&mut window_pid));
        if window_pid != search.pid {
            return true.into();
        }
        if !windows::Win32::UI::WindowsAndMessaging::IsWindowVisible(window).as_bool() {
            return true.into();
        }
        let mut buffer = [0u16; 256];
        let length = GetClassNameW(window, &mut buffer);
        if length > 0 && String::from_utf16_lossy(&buffer[..length as usize]) == GAME_WINDOW_CLASS {
            search.found = Some(window);
            return false.into();
        }
        true.into()
    }

    let mut search = Search { pid, found: None };
    unsafe {
        let _ = EnumWindows(Some(callback), LPARAM(&mut search as *mut _ as isize));
    }
    search.found
}

pub fn main_window_for_pid(pid: u32) -> Option<HWND> {
    struct Search {
        pid: u32,
        found: Option<HWND>,
    }
    unsafe extern "system" fn callback(window: HWND, parameter: LPARAM) -> BOOL {
        let search = &mut *(parameter.0 as *mut Search);
        let mut window_pid = 0u32;
        GetWindowThreadProcessId(window, Some(&mut window_pid));
        if window_pid == search.pid
            && windows::Win32::UI::WindowsAndMessaging::IsWindowVisible(window).as_bool()
        {
            search.found = Some(window);
            return false.into();
        }
        true.into()
    }
    let mut search = Search { pid, found: None };
    unsafe {
        let _ = EnumWindows(Some(callback), LPARAM(&mut search as *mut _ as isize));
    }
    search.found
}

pub fn kill_process(pid: u32, expected: Option<ProcessIdentity>) -> Result<(), String> {
    unsafe {
        let handle = OpenProcess(PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION, false, pid)
            .map_err(|error| error.to_string())?;
        if let Some(expected) = expected {
            match process_identity(handle) {
                Some(identity) if identity == expected => {}
                _ => {
                    let _ = CloseHandle(handle);
                    return Err("The game process restarted; it was left running.".to_string());
                }
            }
        }
        let result = TerminateProcess(handle, 0);
        let _ = CloseHandle(handle);
        result.map_err(|error| error.to_string())
    }
}
