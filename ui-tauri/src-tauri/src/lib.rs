mod commands;
mod models;
mod services;
mod state;

use tauri::Manager;

use state::AppState;

/// Runs the stdio MCP server when the process was started with --mcp.
pub fn run_mcp_if_requested() -> bool {
    if std::env::args().any(|argument| argument.eq_ignore_ascii_case("--mcp")) {
        let code = services::mcp::run();
        std::process::exit(code);
    }
    false
}

pub fn run() {
    services::paths::ensure_dirs();
    let loaded = services::settings::load();
    let app_state = AppState::default();
    *app_state.settings.lock().unwrap_or_else(|e| e.into_inner()) = loaded;

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .manage(app_state)
        .setup(|app| {
            let handle = app.handle().clone();
            let state = handle.state::<AppState>();
            let settings = state.settings_snapshot();
            services::windows::apply_top_most(&handle, &settings);
            // A persisted "Show Console" is applied at startup, as ApplyConsoleEnabled
            // does in the WinForms SynapseX_Load. Defer window creation to the
            // async runtime so WebView2 never builds on the setup thread.
            let console_handle = handle.clone();
            let console_settings = settings.clone();
            tauri::async_runtime::spawn(async move {
                services::windows::show_console(&console_handle, &console_settings);
            });
            services::windows::apply_square_corners(&handle);
            services::monitor::spawn(handle.clone());
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                match window.label() {
                    "main" => {
                        api.prevent_close();
                        use tauri::Emitter;
                        let _ = window.emit("main-close-requested", ());
                    }
                    "console" => {
                        // ExecutionConsoleForm.OnFormClosing cancels a user close.
                        api.prevent_close();
                    }
                    _ => {}
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::backend::backend_discover_runtimes,
            commands::backend::backend_is_attached,
            commands::backend::backend_attach,
            commands::backend::backend_execute,
            commands::backend::backend_execute_selected,
            commands::backend::backend_poll_console,
            commands::backend::backend_poll_errors,
            commands::backend::backend_query_source,
            commands::backend::backend_diagnostic,
            commands::backend::backend_set_console_enabled,
            commands::backend::backend_push_console_enabled,
            commands::backend::backend_clients_get,
            commands::backend::backend_refresh_clients,
            commands::backend::backend_client_set,
            commands::backend::backend_client_remove,
            commands::backend::backend_capture_client,
            commands::backend::backend_kill_client,
            commands::backend::executor_payload_available,
            commands::settings::settings_get,
            commands::settings::settings_update,
            commands::settings::settings_save,
            commands::settings::settings_reset,
            commands::settings::theme_get,
            commands::settings::theme_editor_html,
            commands::settings::theme_dir,
            commands::settings::theme_media_import,
            commands::settings::theme_media_load,
            commands::tabs::tabs_list,
            commands::tabs::tabs_save,
            commands::tabs::tabs_delete,
            commands::tabs::tabs_rename,
            commands::tabs::tabs_clear,
            commands::tabs::tabs_folder,
            commands::scripts::scripts_folder,
            commands::scripts::scripts_list,
            commands::scripts::scripts_read,
            commands::scripts::scripts_create,
            commands::scripts::scripts_rename,
            commands::scripts::scripts_delete,
            commands::scripts::file_read,
            commands::scripts::file_write,
            commands::scripts::get_paths,
            commands::scripts::open_autoexec_folder,
            commands::scripts::open_workspace_folder,
            commands::scripts::open_scripts_folder,
            commands::scripts::open_folder,
            commands::scripthub::scriptblox_browse,
            commands::scripthub::scriptblox_search,
            commands::scripthub::scriptblox_get,
            commands::scripthub::scriptblox_raw,
            commands::scripthub::fetch_image,
            commands::scripthub::fetch_player_headshot,
            commands::system::check_update,
            commands::system::download_update,
            commands::system::cancel_update,
            commands::system::app_version,
            commands::system::exit_app,
            commands::windows::window_open,
            commands::windows::window_apply_top_most,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Synapse X");
}
