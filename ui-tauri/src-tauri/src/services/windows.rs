use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

use crate::models::Settings;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum WindowKind {
    Main,
    Console,
    Options,
    ScriptHub,
    ClientManager,
    AccountKey,
}

impl WindowKind {
    pub fn label(self) -> &'static str {
        match self {
            WindowKind::Main => "main",
            WindowKind::Console => "console",
            WindowKind::Options => "options",
            WindowKind::ScriptHub => "scripthub",
            WindowKind::ClientManager => "clientmanager",
            WindowKind::AccountKey => "accountkey",
        }
    }

    pub fn route(self) -> &'static str {
        match self {
            WindowKind::Main => "",
            WindowKind::Console => "console",
            WindowKind::Options => "options",
            WindowKind::ScriptHub => "scripthub",
            WindowKind::ClientManager => "clientmanager",
            WindowKind::AccountKey => "accountkey",
        }
    }

    /// (width, height, min width, min height, resizable, maximizable)
    fn geometry(self) -> (f64, f64, f64, f64, bool, bool) {
        match self {
            // Form1: 853x381, MinimumSize 853x381, custom resize border.
            WindowKind::Main => (853.0, 381.0, 853.0, 381.0, true, true),
            // ExecutionConsoleForm: 820x460, MinimumSize 560x320.
            WindowKind::Console => (820.0, 460.0, 560.0, 320.0, true, false),
            // Form4 Options: 330x430.
            WindowKind::Options => (330.0, 430.0, 330.0, 430.0, false, false),
            // Form3 Script Hub: 464x390.
            WindowKind::ScriptHub => (464.0, 390.0, 464.0, 390.0, false, false),
            // Form5 Client Manager: 500x500.
            WindowKind::ClientManager => (500.0, 500.0, 500.0, 500.0, false, false),
            // Form2 Account Key: 530x120.
            WindowKind::AccountKey => (530.0, 120.0, 530.0, 120.0, false, false),
        }
    }
}

fn focus_existing(window: &WebviewWindow) {
    let _ = window.unminimize();
    let _ = window.show();
    let _ = window.set_focus();
}

pub fn open(app: &AppHandle, kind: WindowKind, settings: &Settings) -> Result<(), String> {
    if let Some(window) = app.get_webview_window(kind.label()) {
        focus_existing(&window);
        return Ok(());
    }
    if kind == WindowKind::Main {
        return Err("the main window does not exist".to_string());
    }
    let (width, height, min_width, min_height, resizable, maximizable) = kind.geometry();
    let route = kind.route();
    let url = if route.is_empty() {
        "index.html".to_string()
    } else {
        format!("index.html#/{route}")
    };
    let builder = WebviewWindowBuilder::new(app, kind.label(), WebviewUrl::App(url.into()))
        .title("Synapse X")
        .inner_size(width, height)
        .min_inner_size(min_width, min_height)
        .resizable(resizable)
        .maximizable(maximizable)
        .minimizable(true)
        .closable(true)
        .decorations(false)
        .center()
        .focused(kind != WindowKind::Console)
        .always_on_top(settings.top_most)
        .visible(true);
    builder.build().map(|_| ()).map_err(|error| error.to_string())
}

pub fn show_console(app: &AppHandle, settings: &Settings) {
    if !settings.console_enabled {
        return;
    }
    let _ = open(app, WindowKind::Console, settings);
}

pub fn close_console(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("console") {
        // destroy() skips the CloseRequested guard that keeps a user from
        // closing the console by hand, matching OnFormClosing in WinForms.
        let _ = window.destroy();
    }
}

pub fn apply_top_most(app: &AppHandle, settings: &Settings) {
    for label in ["main", "console", "options", "scripthub", "clientmanager", "accountkey"] {
        if let Some(window) = app.get_webview_window(label) {
            let _ = window.set_always_on_top(settings.top_most);
        }
    }
}

pub fn open_account_key_if_requested(app: &AppHandle, settings: &Settings) {
    if std::env::args().any(|argument| argument.eq_ignore_ascii_case("--account-key")) {
        let _ = open(app, WindowKind::AccountKey, settings);
    }
}
