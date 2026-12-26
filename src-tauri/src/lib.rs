pub mod commands;
pub mod managers;
pub mod models;
pub mod platform;
pub mod startup;
pub mod usage_stats;
pub mod utils;

use std::sync::{mpsc, Mutex};

use tauri::Manager;
use tracing_subscriber::EnvFilter;

use commands::data_commands::{BackupState, UpdateState};
use commands::engine_commands::EngineState;
use commands::shortcut_commands::ShortcutState;
use commands::startup_commands::StartupState;
use commands::tray_commands::TrayMgrState;
use commands::{AppState, PreferencesState};
use managers::engine_manager::EngineManager;
use managers::shortcut_manager::ShortcutManager;
use managers::storage::get_config_dir;
use managers::tray_manager::TrayManager;
use managers::update_manager::UpdateManager;

/// Initialize the tracing subscriber for structured logging.
fn init_tracing() {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();
}

/// Ends the app because of a problem that leaves nothing to work with.
fn exit_with_error(message: &str) -> ! {
    tracing::error!("{}", message);
    eprintln!("MuttonText: {message}");
    std::process::exit(1);
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    init_tracing();

    let data_dir = get_config_dir().unwrap_or_else(|e| {
        exit_with_error(&format!(
            "cannot start because there is no directory for its data: {e}. \
             Is the HOME environment variable set?"
        ))
    });
    // Two instances would expand everything twice and overwrite each other's files.
    // The lock is held until the end of the process.
    let _lock = startup::lock_data_dir(&data_dir).unwrap_or_else(|e| {
        tracing::info!("Not starting: {}", e);
        eprintln!("{}", startup::already_running_message(&data_dir));
        std::process::exit(0);
    });
    // Everything below degrades instead of failing, see `startup`.
    let data = startup::open_user_data(&data_dir);
    let mut warnings = data.warnings;
    let shortcut_manager = ShortcutManager::new();
    let tray_manager = TrayManager::new();
    let update_manager = UpdateManager::new(env!("CARGO_PKG_VERSION").to_string());

    // Check accessibility permissions on macOS (required for keyboard monitoring)
    #[cfg(target_os = "macos")]
    {
        use platform::check_accessibility_permission_with_prompt;
        use platform::PermissionStatus;

        let status = check_accessibility_permission_with_prompt(true);
        if status != PermissionStatus::Granted {
            tracing::warn!(
                "Accessibility permission may not be granted. MuttonText needs Accessibility access \
                 to monitor keystrokes. Please grant access in System Settings → Privacy & \
                 Security → Accessibility. Starting engine anyway (rdev will report if events fail)."
            );
        } else {
            tracing::info!("Accessibility permission confirmed granted");
        }
    }

    // Always try to start the engine — rdev::listen will silently receive no
    // events if accessibility is not granted, but the AXIsProcessTrusted check
    // can be unreliable on macOS Ventura with ad-hoc signed apps.
    let mut engine_manager = EngineManager::new();
    let (used, uses) = mpsc::channel();
    engine_manager.on_combo_used(move |id| {
        // This only fails if the thread that counts the uses is gone.
        let _ = used.send(id);
    });
    warnings.extend(startup::start_engine(
        &engine_manager,
        &data.combos,
        &data.preferences,
    ));
    for warning in &warnings {
        tracing::warn!("{}", warning);
    }

    // Captured before the preferences are moved into Tauri state
    let start_at_login = data.preferences.get().start_at_login;
    let recovered = data.recovered;

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            None,
        ))
        .setup(move |app| {
            use tauri_plugin_autostart::ManagerExt;
            let autolaunch = app.autolaunch();
            if start_at_login {
                let _ = autolaunch.enable();
            } else {
                let _ = autolaunch.disable();
            }

            if !recovered {
                commands::data_commands::auto_backup(app.handle());
            }

            let handle = app.handle().clone();
            app.state::<EngineState>().set_window_check(move |label| {
                let window = handle.get_webview_window(label);
                // If this cannot be found out, the last event counts.
                window.is_some_and(|window| window.is_focused().unwrap_or(true))
            });

            let handle = app.handle().clone();
            std::thread::spawn(move || {
                let library = handle.state::<AppState>();
                usage_stats::record_uses(uses, &library, usage_stats::SAVE_DELAY);
            });

            Ok(())
        })
        .manage(AppState::new(data.combos))
        .manage(ShortcutState {
            shortcut_manager: Mutex::new(shortcut_manager),
        })
        .manage(TrayMgrState {
            tray_manager: Mutex::new(tray_manager),
        })
        .manage(PreferencesState::new(data.preferences))
        .manage(BackupState {
            backup_manager: Mutex::new(data.backups),
        })
        .manage(StartupState { warnings })
        .manage(UpdateState {
            update_manager: Mutex::new(update_manager),
        })
        .manage(EngineState {
            engine: Mutex::new(engine_manager),
        })
        .invoke_handler(tauri::generate_handler![
            // Combo commands
            commands::combo_commands::get_all_combos,
            commands::combo_commands::get_combo,
            commands::combo_commands::create_combo,
            commands::combo_commands::update_combo,
            commands::combo_commands::delete_combo,
            commands::combo_commands::duplicate_combo,
            commands::combo_commands::move_combo_to_group,
            commands::combo_commands::toggle_combo,
            commands::combo_commands::set_combos_enabled,
            commands::combo_commands::get_keyword_warning,
            // Group commands
            commands::group_commands::get_all_groups,
            commands::group_commands::get_group,
            commands::group_commands::create_group,
            commands::group_commands::update_group,
            commands::group_commands::delete_group,
            commands::group_commands::toggle_group,
            commands::group_commands::reorder_groups,
            // Picker commands
            commands::picker_commands::open_picker_window,
            commands::picker_commands::close_picker_window,
            commands::picker_commands::search_combos,
            // Shortcut commands
            commands::shortcut_commands::register_picker_shortcut,
            commands::shortcut_commands::unregister_picker_shortcut,
            commands::shortcut_commands::get_picker_shortcut,
            commands::shortcut_commands::get_default_picker_shortcut,
            commands::shortcut_commands::set_shortcut_enabled,
            commands::shortcut_commands::is_shortcut_enabled,
            // Tray commands
            commands::tray_commands::get_tray_state,
            commands::tray_commands::set_tray_enabled,
            commands::tray_commands::get_tray_menu_items,
            // Preferences commands
            commands::preferences_commands::get_preferences,
            commands::preferences_commands::update_preferences,
            commands::preferences_commands::reset_preferences,
            commands::preferences_commands::get_excluded_apps,
            commands::preferences_commands::add_excluded_app,
            commands::preferences_commands::remove_excluded_app,
            // Data commands (import/export/backup/update)
            commands::data_commands::import_combos,
            commands::data_commands::preview_import,
            commands::data_commands::export_combos,
            commands::data_commands::export_combos_to_file,
            commands::data_commands::create_backup,
            commands::data_commands::restore_backup,
            commands::data_commands::list_backups,
            commands::data_commands::delete_backup,
            commands::data_commands::check_for_updates,
            commands::data_commands::skip_update_version,
            // Startup commands
            commands::startup_commands::get_startup_warnings,
            // Engine commands
            commands::engine_commands::start_engine,
            commands::engine_commands::stop_engine,
            commands::engine_commands::restart_engine,
            commands::engine_commands::pause_engine,
            commands::engine_commands::resume_engine,
            commands::engine_commands::get_engine_status,
            commands::engine_commands::check_accessibility,
            commands::engine_commands::request_accessibility,
        ])
        .build(tauri::generate_context!())
        .unwrap_or_else(|e| exit_with_error(&format!("the window could not be opened: {e}")))
        .run(|app, event| match event {
            tauri::RunEvent::Exit => usage_stats::save_uses(&app.state::<AppState>()),
            tauri::RunEvent::WindowEvent { label, event, .. } => {
                app.state::<EngineState>().on_window_event(&label, &event);
            }
            _ => {}
        });
}

#[cfg(test)]
mod tests {
    #[test]
    fn test_app_crate_compiles() {
        // Compiling this module is the test. Do not reference `run` here: it links
        // Tauri's dialog code, which needs a comctl32 v6 manifest that the Windows
        // test binary does not have, so the whole test run would fail to start.
    }
}
