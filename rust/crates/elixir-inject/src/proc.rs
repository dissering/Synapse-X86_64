                                                                       
   
                                                                            
                                                                                 
                                                                                
                                                             

use std::collections::HashMap;

use elixir_win::types::*;
use elixir_win::{k32, ntdll, psapi, user32};

const RUNTIME_FLAG: &str = "--elixir-runtime";
const GAME_CLIENT_EXE: &str = "ElixirGameClient.exe";
const LEGACY_ELIXIR_EXE: &str = "Elixir.exe";
const GAME_WINDOW_CLASS: &str = "ElixirGameWindow";
const LAUNCHER_WINDOW_CLASS: &str = "ElixirLauncherWindow";

#[derive(Debug, Clone)]
pub struct ProcessInfo {
    pub pid: u32,
    pub exe: String,
    pub command_line: String,
    pub working_set: usize,
    pub windows: Vec<String>,
    pub has_runtime_flag: bool,
    pub has_game_window: bool,
    pub has_launcher_window: bool,
}

impl ProcessInfo {
    pub fn is_game_client_name(&self) -> bool {
        self.exe.eq_ignore_ascii_case(GAME_CLIENT_EXE)
    }

    pub fn is_runtime(&self) -> bool {
        if self.has_runtime_flag || self.is_game_client_name() {
            return true;
        }
        !self.has_launcher_window
            && self.has_game_window
            && self.working_set > 512 * 1024 * 1024
    }

    pub fn describe(&self) -> String {
        format!(
            "pid={} exe={} ws={}MB runtime_flag={} game_window={} launcher_window={} windows={:?} cmd={}",
            self.pid,
            self.exe,
            self.working_set / (1024 * 1024),
            self.has_runtime_flag,
            self.has_game_window,
            self.has_launcher_window,
            self.windows,
            truncate_command(&self.command_line, 240)
        )
    }
}

fn is_runtime_process_name(name: &str) -> bool {
    name.eq_ignore_ascii_case(GAME_CLIENT_EXE) || name.eq_ignore_ascii_case(LEGACY_ELIXIR_EXE)
}

fn truncate_command(value: &str, limit: usize) -> String {
    if value.chars().count() <= limit {
        return value.to_string();
    }
    let mut text: String = value.chars().take(limit).collect();
    text.push_str(" ...");
    text
}

fn windows_by_pid() -> HashMap<u32, Vec<String>> {
    let mut map: HashMap<u32, Vec<String>> = HashMap::new();
    for window in user32::enum_windows() {
        if window.class_name.is_empty() {
            continue;
        }
        map.entry(window.pid)
            .or_default()
            .push(window.class_name);
    }
    map
}

                                                                                
pub fn find_elixir_processes() -> Vec<ProcessInfo> {
    let mut found = Vec::new();
    let snapshots = windows_by_pid();

    let snapshot = match k32::OwnedHandle::new(unsafe {
        k32::CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)
    }) {
        Some(handle) => handle,
        None => {
            crate::log::warn(&format!(
                "CreateToolhelp32Snapshot failed ({})",
                k32::last_error()
            ));
            return found;
        }
    };

    let mut entry = ProcessEntry32W::zeroed();
    if unsafe { k32::Process32FirstW(snapshot.raw(), &mut entry) } == 0 {
        crate::log::warn(&format!("Process32FirstW failed ({})", k32::last_error()));
        return found;
    }
    let mut seen = 0usize;
    let mut sample = Vec::new();
    loop {
        seen += 1;
        let name = entry.exe_name();
        if sample.len() < 12 { sample.push(name.clone()); }
        if is_runtime_process_name(&name) {
            if let Some(info) = describe_process(entry.process_id, &name, &snapshots) {
                found.push(info);
            }
        }
        if unsafe { k32::Process32NextW(snapshot.raw(), &mut entry) } == 0 {
            break;
        }
    }
    if found.is_empty() {
        crate::log::warn(&format!(
            "process snapshot contained {seen} entries but no {GAME_CLIENT_EXE} or {LEGACY_ELIXIR_EXE} (sample={sample:?}, next_error={})",
            k32::last_error()
        ));
    }
    found.sort_by_key(|info| info.pid);
    found
}

fn describe_process(
    pid: u32,
    exe: &str,
    snapshots: &HashMap<u32, Vec<String>>,
) -> Option<ProcessInfo> {
    let handle = k32::OwnedHandle::new(unsafe {
        k32::OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid)
    });
    let (command_line, working_set) = match handle.as_ref() {
        Some(process) => (
            ntdll::process_command_line(process.raw()).unwrap_or_default(),
            psapi::working_set(process.raw()).unwrap_or(0),
        ),
        None => (String::new(), 0),
    };

    let windows = snapshots.get(&pid).cloned().unwrap_or_default();
    let has_game_window = windows.iter().any(|class| class == GAME_WINDOW_CLASS);
    let has_launcher_window = windows.iter().any(|class| class == LAUNCHER_WINDOW_CLASS);
    let has_runtime_flag = command_line
        .to_ascii_lowercase()
        .contains(&RUNTIME_FLAG.to_ascii_lowercase());

    Some(ProcessInfo {
        pid,
        exe: exe.to_string(),
        command_line,
        working_set,
        windows,
        has_runtime_flag,
        has_game_window,
        has_launcher_window,
    })
}

pub fn runtime_of(processes: &[ProcessInfo]) -> Option<ProcessInfo> {
    let mut candidates: Vec<&ProcessInfo> =
        processes.iter().filter(|info| info.is_runtime()).collect();
    candidates.sort_by_key(|info| {
        std::cmp::Reverse((
            info.is_game_client_name(),
            info.has_runtime_flag,
            info.has_game_window,
            info.working_set,
        ))
    });
    candidates.first().map(|info| (*info).clone())
}
