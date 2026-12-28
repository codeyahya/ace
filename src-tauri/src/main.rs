#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use tauri::{Builder, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};

mod codex;
mod commands;
mod config;
mod executor;
mod extensions;
mod fs;
mod fs_watcher;
mod git;
mod languages;
mod lsp_manager;
mod terminal_manager;
mod tool_resolver;

static EXTERNAL_WINDOW_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Give console based tools one hidden console to inherit in packaged Windows
/// builds. CREATE_NO_WINDOW on a parent does not propagate to cargo/rustc and
/// other grandchildren, so those tools otherwise each open their own window.
#[cfg(windows)]
fn prepare_hidden_child_console() {
    use std::ffi::c_void;

    #[link(name = "kernel32")]
    extern "system" {
        fn AllocConsole() -> i32;
        fn GetConsoleWindow() -> *mut c_void;
    }
    #[link(name = "user32")]
    extern "system" {
        fn ShowWindow(window: *mut c_void, command: i32) -> i32;
    }

    unsafe {
        // In dev mode the app already has the developer's console. Keep it as
        // is; packaged GUI builds have no console and get a hidden one here.
        if GetConsoleWindow().is_null() && AllocConsole() != 0 {
            let window = GetConsoleWindow();
            if !window.is_null() {
                const SW_HIDE: i32 = 0;
                ShowWindow(window, SW_HIDE);
            }
        }
    }
}

fn should_create_external_window(existing_window_count: usize) -> bool {
    existing_window_count != 1
}

fn create_external_window(
    app: &tauri::AppHandle,
    label: String,
) -> Result<tauri::WebviewWindow, String> {
    WebviewWindowBuilder::new(
        app,
        label,
        WebviewUrl::App("index.html?aceppBlankWindow=1".into()),
    )
    .title("Awesome Code Editor++")
    .inner_size(1200.0, 800.0)
    .decorations(false)
    .shadow(false)
    .resizable(true)
    .build()
    .map_err(|error| format!("Could not create an ACE++ window: {error}"))
}

fn queue_external_paths(app: &tauri::AppHandle, paths: Vec<String>) {
    if paths.is_empty() {
        return;
    }

    let should_schedule = {
        let state = app.state::<commands::PendingLaunchPaths>();
        let mut pending = state
            .0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        pending.incoming_paths.extend(paths);
        pending.generation = pending.generation.wrapping_add(1);
        if pending.app_ready && !pending.dispatch_scheduled {
            pending.dispatch_scheduled = true;
            true
        } else {
            false
        }
    };

    if should_schedule {
        schedule_external_path_dispatch(app.clone());
    }
}

fn schedule_external_path_dispatch(app: tauri::AppHandle) {
    std::thread::spawn(move || {
        let mut observed_generation = None;
        loop {
            std::thread::sleep(Duration::from_millis(60));
            let paths = {
                let state = app.state::<commands::PendingLaunchPaths>();
                let mut pending = state
                    .0
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                if !pending.app_ready || pending.incoming_paths.is_empty() {
                    pending.dispatch_scheduled = false;
                    return;
                }

                if observed_generation != Some(pending.generation) {
                    observed_generation = Some(pending.generation);
                    continue;
                }

                pending.dispatch_scheduled = false;
                std::mem::take(&mut pending.incoming_paths)
            };
            route_external_paths(&app, paths);
            return;
        }
    });
}

fn route_external_paths(app: &tauri::AppHandle, paths: Vec<String>) {
    let mut windows = app.webview_windows();
    let window_count = windows.len();
    let target = if should_create_external_window(window_count) {
        let label = if window_count == 0 {
            "main".to_string()
        } else {
            format!(
                "acepp-external-{}-{}",
                std::process::id(),
                EXTERNAL_WINDOW_COUNTER.fetch_add(1, Ordering::Relaxed)
            )
        };
        create_external_window(app, label).ok()
    } else {
        windows.drain().next().map(|(_, window)| window)
    };

    if let Some(window) = target {
        let state = app.state::<commands::PendingLaunchPaths>();
        state
            .0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .by_window
            .entry(window.label().to_string())
            .or_default()
            .extend(paths);
        let _ = window.set_focus();
        let _ = window.emit("ace:launch-paths-pending", ());
    } else {
        eprintln!("Could not select or create a window for Explorer paths.");
    }
}

fn main() {
    if let Some(argument) = std::env::args().nth(1) {
        if let Some(result) = commands::handle_installer_command(&argument) {
            if let Err(error) = result {
                eprintln!("ACE++ installer integration command failed: {error}");
                std::process::exit(1);
            }
            return;
        }
    }

    #[cfg(windows)]
    prepare_hidden_child_console();

    Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, args, cwd| {
            let paths = commands::collect_launch_paths(args, std::path::Path::new(&cwd));

            queue_external_paths(app, paths);
        }))
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_opener::init())
        .manage(commands::AppState {
            watcher_handles: tokio::sync::Mutex::new(std::collections::HashMap::new()),
        })
        .manage(commands::PendingLaunchPaths(std::sync::Mutex::new(
            commands::PendingLaunchState::default(),
        )))
        .manage(crate::commands::AppProcesses::new())
        .manage(crate::commands::AppLspManager::new())
        .manage(crate::commands::AppTerminalManager::new())
        .manage(extensions::ExtensionOperationLock(tokio::sync::Mutex::new(
            (),
        )))
        .manage(codex::CodexServer::new())
        .setup(|app| {
            if let Err(error) = extensions::initialize_managed_path(app.handle()) {
                eprintln!("Could not initialize ACE extension PATH; using inherited PATH: {error}");
            }
            #[cfg(debug_assertions)]
            {
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.open_devtools();
                }
            }
            let should_schedule = {
                let state = app.state::<commands::PendingLaunchPaths>();
                let mut pending = state
                    .0
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                pending.app_ready = true;
                if !pending.incoming_paths.is_empty() && !pending.dispatch_scheduled {
                    pending.dispatch_scheduled = true;
                    true
                } else {
                    false
                }
            };
            if should_schedule {
                schedule_external_path_dispatch(app.handle().clone());
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::open_dialog,
            commands::read_dir,
            commands::git_snapshot,
            commands::git_diff,
            commands::search_files,
            commands::search_in_files,
            commands::path_is_directory,
            commands::read_file,
            commands::read_image_data,
            commands::write_file,
            commands::create_file,
            commands::create_dir,
            commands::rename_path,
            commands::copy_path,
            commands::reveal_path,
            commands::delete_path,
            commands::watch_add,
            commands::watch_remove,
            commands::execute_code,
            commands::kill_process,
            commands::terminal_start,
            commands::terminal_write,
            commands::terminal_resize,
            commands::terminal_interrupt,
            commands::terminal_set_directory,
            commands::terminal_run_code,
            commands::terminal_close,
            commands::extensions_catalogue,
            commands::extensions_installed,
            commands::extensions_install,
            commands::extensions_uninstall,
            commands::read_config_cmd,
            commands::write_config_cmd,
            commands::set_last_workspace_cmd,
            commands::get_ui_source,
            commands::write_ui_source,
            commands::register_context_menu,
            commands::get_launch_paths,
            commands::take_pending_launch_paths,
            commands::lsp_start,
            commands::lsp_resolve_project_root,
            commands::lsp_send,
            commands::lsp_stop,
            commands::codex_status,
            commands::codex_request,
            commands::codex_respond,
            commands::open_codex_auth_url,
        ])
        .build(tauri::generate_context!())
        .expect("error while building Tauri application")
        .run(|app, event| {
            if matches!(event, tauri::RunEvent::Exit) {
                if let Some(server) = app.try_state::<codex::CodexServer>() {
                    tauri::async_runtime::block_on(server.shutdown());
                }
            }
        });
}

#[cfg(test)]
mod tests {
    use super::should_create_external_window;

    #[test]
    fn explorer_launch_creates_window_when_none_are_open() {
        assert!(should_create_external_window(0));
    }

    #[test]
    fn explorer_launch_reuses_the_only_open_window() {
        assert!(!should_create_external_window(1));
    }

    #[test]
    fn explorer_launch_creates_window_when_multiple_are_open() {
        assert!(should_create_external_window(2));
    }
}
