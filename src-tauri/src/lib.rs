pub mod commands;
pub mod managers;
pub mod models;
pub mod platform;
pub mod utils;

use std::sync::Mutex;

use tracing_subscriber::EnvFilter;

use commands::data_commands::{BackupState, UpdateState};
use commands::engine_commands::EngineState;
use commands::preferences_commands::PreferencesState;
use commands::shortcut_commands::ShortcutState;
use commands::tray_commands::TrayMgrState;
use commands::AppState;
use managers::backup_manager::BackupManager;
use managers::combo_manager::ComboManager;
use managers::combo_storage::ComboStorage;
use managers::engine_manager::EngineManager;
use managers::preferences_manager::PreferencesManager;
use managers::shortcut_manager::ShortcutManager;
use managers::storage::{get_backups_dir, get_combos_path, get_preferences_path};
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

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    init_tracing();

    let combos_path = get_combos_path().expect("Failed to resolve combos.json path");
    let storage = ComboStorage::new(combos_path);
    let manager = ComboManager::new(storage).expect("Failed to initialize ComboManager");
    let shortcut_manager = ShortcutManager::new();
    let tray_manager = TrayManager::new();
    let preferences_path = get_preferences_path().expect("Failed to resolve preferences.json path");
    let preferences_manager =
        PreferencesManager::new(preferences_path).expect("Failed to initialize PreferencesManager");
    let backups_dir = get_backups_dir().expect("Failed to resolve backups directory");
    let backup_manager = BackupManager::new(backups_dir);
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

    // Initialize expansion engine
    let engine_manager = EngineManager::new();

    // Load initial combos and preferences into engine
    let combos = manager.get_all_combos();
    engine_manager
        .load_combos(&combos)
        .expect("Failed to load combos into engine");

    let preferences = preferences_manager.get();
    engine_manager
        .apply_preferences(preferences)
        .expect("Failed to apply preferences to engine");

    // Always start the engine — rdev::listen will silently receive no events
    // if accessibility is not granted, but the AXIsProcessTrusted check can be
    // unreliable on macOS Ventura with ad-hoc signed apps.
    engine_manager
        .start()
        .expect("Failed to start expansion engine");

    // Capture start_at_login before moving preferences_manager into Tauri state
    let start_at_login = preferences.start_at_login;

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

            commands::data_commands::auto_backup(app.handle());

            Ok(())
        })
        .manage(AppState {
            combo_manager: Mutex::new(manager),
        })
        .manage(ShortcutState {
            shortcut_manager: Mutex::new(shortcut_manager),
        })
        .manage(TrayMgrState {
            tray_manager: Mutex::new(tray_manager),
        })
        .manage(PreferencesState {
            preferences_manager: Mutex::new(preferences_manager),
        })
        .manage(BackupState {
            backup_manager: Mutex::new(backup_manager),
        })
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
            // Group commands
            commands::group_commands::get_all_groups,
            commands::group_commands::get_group,
            commands::group_commands::create_group,
            commands::group_commands::update_group,
            commands::group_commands::delete_group,
            commands::group_commands::toggle_group,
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
            commands::data_commands::create_backup,
            commands::data_commands::restore_backup,
            commands::data_commands::list_backups,
            commands::data_commands::delete_backup,
            commands::data_commands::check_for_updates,
            commands::data_commands::skip_update_version,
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
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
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
