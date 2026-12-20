use std::path::PathBuf;

mod client;
mod inject;
mod log;
mod proc;

const PRINT_TEST: &str = r#"print("elixir-rust print test", 1 + 1, 2 * 21)"#;

const LOOP_TEST: &str = r#"local total = 0
for i = 1, 10000 do
    total = total + i
end
print("elixir-rust loop test", total)"#;

const GRAVITY_TEST: &str = r#"local ws = game:GetService("Workspace")
local original = ws.Gravity
ws.Gravity = original + 0.5
local moved = ws.Gravity
ws.Gravity = original
print("elixir-rust gravity test", original, moved, ws.Gravity)"#;

fn default_dll_path() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let exe_dir = exe.parent()?.to_path_buf();
    let mut candidates = vec![
        exe_dir.join("synapse_x_executor.dll"),
        exe_dir.join("../../../build/synapse_x_executor.dll"),
        PathBuf::from(
            r"C:\Users\user\Documents\external for elixir\build\synapse_x_executor.dll",
        ),
    ];
    if let Ok(value) = std::env::var("ELIXIR_EXECUTOR_DLL") {
        candidates.insert(0, PathBuf::from(value));
    }
    candidates.into_iter().find(|path| path.is_file())
}

fn main() {
    std::process::exit(run());
}

fn run() -> i32 {
    let log_path = log::init(log::default_path());
    log::step("synapse_x_inject (rust) ??? injection test run");
    log::info(&format!("log file: {}", log_path.display()));
    log::info(&format!("os: {}", std::env::consts::OS));

    log::step("enumerating Elixir runtime processes");
    let processes = proc::find_elixir_processes();
    if processes.is_empty() {
        log::error("no Elixir runtime is running (ElixirGameClient.exe / Elixir.exe); start the game first");
        return 1;
    }
    for info in &processes {
        log::info(&info.describe());
    }

    let target = match proc::runtime_of(&processes) {
        Some(info) => {
            log::ok(&format!(
                "runtime process: pid {} ({} MB, game window {})",
                info.pid,
                info.working_set / (1024 * 1024),
                info.has_game_window
            ));
            info
        }
        None => {
            log::error("no Elixir runtime found: no ElixirGameClient.exe or --elixir-runtime process with a game window");
            return 1;
        }
    };

    if !target.has_game_window {
        log::warn("the chosen process has no ElixirGameWindow; the game may not be in a place yet");
    }
    if !target.has_runtime_flag && !target.is_game_client_name() {
        log::warn("the chosen process did not expose --elixir-runtime; using the window/heap heuristic");
    }

    let pid = target.pid;

    let already = client::probe(pid).unwrap_or(false);
    if already {
        log::ok("the runtime already answers on the control pipe; skipping injection");
    } else {
        let dll = match default_dll_path() {
            Some(path) => path,
            None => {
                log::error("synapse_x_executor.dll was not found next to this exe");
                return 1;
            }
        };
        log::info(&format!("payload: {}", dll.display()));
        match inject::inject(pid, &dll) {
            Ok(report) => {
                log::ok(&format!(
                    "injected: module base {:#x}, LoadLibraryW at {:#x} ({} path bytes)",
                    report.module_base, report.load_library_address, report.path_bytes
                ));
                log::info(&format!(
                    "kernel32 local {:#x} remote {:#x}",
                    report.kernel32_local, report.kernel32_remote
                ));
            }
            Err(error) => {
                log::error(&format!("injection failed: {error}"));
                return 1;
            }
        }
    }

    if !client::wait_for_pipe(pid, 15_000) {
        log::error("the payload loaded but never opened its control pipe");
        return 1;
    }

    let mut failures = 0usize;

    log::ok("probe 'P' -> attached");

    match client::version(pid) {
        Ok(version) => {
            log::ok(&format!("protocol version 'V' -> {version}"));
            if !matches!(version, 2 | 3) {
                log::warn("unsupported protocol version: detailed results may be unavailable");
            }
        }
        Err(error) => {
            log::error(&format!("version query failed: {error}"));
            failures += 1;
        }
    }

    match client::identity(pid) {
        Ok(identity) => log::info(&format!("identity 'I' -> {identity:?}")),
        Err(error) => {
            log::warn(&format!("identity query failed: {error}"));
        }
    }

    match client::diagnostic(pid) {
        Ok(text) => log::info(&format!("diagnostic 'D' -> {text}")),
        Err(error) => log::warn(&format!("diagnostic query failed: {error}")),
    }

    log::step("running the execution tests");
    for (name, script) in [
        ("print", PRINT_TEST),
        ("loop", LOOP_TEST),
        ("gravity", GRAVITY_TEST),
    ] {
        match client::execute(pid, script) {
            Ok((true, diagnostic)) => {
                log::ok(&format!("{name}: chunk loaded and dispatched into the guest VM"));
                if !diagnostic.is_empty() {
                    log::info(&format!("{name}: note {diagnostic:?}"));
                }
            }
            Ok((false, diagnostic)) => {
                log::error(&format!("{name}: {diagnostic}"));
                failures += 1;
            }
            Err(error) => {
                log::error(&format!("{name}: {error}"));
                failures += 1;
            }
        }
    }

    match client::diagnostic(pid) {
        Ok(text) => log::info(&format!("post-run diagnostic 'D' -> {text}")),
        Err(error) => log::warn(&format!("post-run diagnostic failed: {error}")),
    }

    let payload_log = std::env::var("LOCALAPPDATA")
        .map(|base| format!("{base}\\synapse_x_executor\\log.txt"))
        .unwrap_or_else(|_| "%LOCALAPPDATA%\\synapse_x_executor\\log.txt".to_string());
    log::info(&format!("payload log: {payload_log}"));

    if failures == 0 {
        log::step("RESULT: injection and guest execution passed");
        0
    } else {
        log::step(&format!("RESULT: {failures} check(s) failed"));
        1
    }
}
