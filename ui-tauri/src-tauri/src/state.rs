use std::collections::{HashMap, HashSet};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use tokio::sync::Mutex as AsyncMutex;

use crate::models::{ClientEntry, Settings};

#[derive(Clone, Debug)]
pub struct PreparedRuntime {
    pub start_filetime: u64,
    pub tag: String,
    pub session: u64,
}

#[derive(Default)]
pub struct LastIds {
    pub script_errors: HashMap<u32, u64>,
    pub console_output: HashMap<u32, u64>,
}

pub struct AppState {
    pub settings: Mutex<Settings>,
    /// Ordered by PID the way the WinForms ObservableDictionary is filled.
    pub clients: Mutex<Vec<ClientEntry>>,
    pub attached_tags: Mutex<HashMap<u32, String>>,
    pub prepared: Mutex<HashMap<u32, PreparedRuntime>>,
    pub preparation_locks: Mutex<HashMap<u32, Arc<AsyncMutex<()>>>>,
    pub execution_locks: Mutex<HashMap<u32, Arc<AsyncMutex<()>>>>,
    pub last_ids: Mutex<LastIds>,
    pub no_save: AtomicBool,
    pub last_queued: Mutex<(String, Option<Instant>)>,
    pub autoexec_done: Mutex<HashSet<(u32, u64)>>,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            settings: Mutex::new(Settings::default()),
            clients: Mutex::new(Vec::new()),
            attached_tags: Mutex::new(HashMap::new()),
            prepared: Mutex::new(HashMap::new()),
            preparation_locks: Mutex::new(HashMap::new()),
            execution_locks: Mutex::new(HashMap::new()),
            last_ids: Mutex::new(LastIds::default()),
            no_save: AtomicBool::new(false),
            last_queued: Mutex::new((String::new(), None)),
            autoexec_done: Mutex::new(HashSet::new()),
        }
    }
}

impl AppState {
    pub fn settings_snapshot(&self) -> Settings {
        self.settings.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn clients_snapshot(&self) -> Vec<ClientEntry> {
        self.clients.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn selected_pids(&self) -> Vec<u32> {
        self.clients
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .filter(|entry| entry.selected)
            .map(|entry| entry.pid)
            .collect()
    }

    pub fn set_client(&self, pid: u32, selected: bool) {
        let mut clients = self.clients.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(entry) = clients.iter_mut().find(|entry| entry.pid == pid) {
            entry.selected = selected;
        } else {
            clients.push(ClientEntry { pid, selected });
        }
    }

    pub fn remove_client(&self, pid: u32) -> bool {
        let mut clients = self.clients.lock().unwrap_or_else(|e| e.into_inner());
        let before = clients.len();
        clients.retain(|entry| entry.pid != pid);
        clients.len() != before
    }

    pub fn ensure_client(&self, pid: u32) -> bool {
        let mut clients = self.clients.lock().unwrap_or_else(|e| e.into_inner());
        if clients.iter().any(|entry| entry.pid == pid) {
            return false;
        }
        let any_selected = clients.iter().any(|entry| entry.selected);
        clients.push(ClientEntry { pid, selected: !any_selected });
        true
    }

    pub fn execution_lock(&self, pid: u32) -> Arc<AsyncMutex<()>> {
        self.execution_locks
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .entry(pid)
            .or_insert_with(|| Arc::new(AsyncMutex::new(())))
            .clone()
    }

    pub fn preparation_lock(&self, pid: u32) -> Arc<AsyncMutex<()>> {
        self.preparation_locks
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .entry(pid)
            .or_insert_with(|| Arc::new(AsyncMutex::new(())))
            .clone()
    }

    pub fn attached_tag(&self, pid: u32) -> Option<String> {
        self.attached_tags.lock().unwrap_or_else(|e| e.into_inner()).get(&pid).cloned()
    }

    pub fn set_attached_tag(&self, pid: u32, tag: &str) {
        self.attached_tags
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(pid, tag.to_string());
    }

    pub fn prepared_runtime(&self, pid: u32) -> Option<PreparedRuntime> {
        self.prepared.lock().unwrap_or_else(|e| e.into_inner()).get(&pid).cloned()
    }

    pub fn set_prepared(&self, pid: u32, runtime: PreparedRuntime) {
        self.prepared.lock().unwrap_or_else(|e| e.into_inner()).insert(pid, runtime);
    }

    pub fn clear_prepared(&self, pid: u32) {
        self.prepared.lock().unwrap_or_else(|e| e.into_inner()).remove(&pid);
    }
}
