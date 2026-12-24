//! Tauri IPC command for problems that were found while the app started.

use tauri::State;

/// Messages for the user that were recorded during startup.
pub struct StartupState {
    pub warnings: Vec<String>,
}

/// Returns the messages from the startup, oldest first. They stay available, so
/// that a reload of the window does not lose them; the frontend lets the user
/// dismiss them.
#[tauri::command]
pub fn get_startup_warnings(state: State<'_, StartupState>) -> Vec<String> {
    state.warnings.clone()
}
