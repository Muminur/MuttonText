//! Tauri IPC command handlers.

use crate::managers::combo_manager::ComboManager;
use std::sync::Mutex;

pub mod combo_commands;
pub mod data_commands;
pub mod engine_commands;
pub mod error;
pub mod group_commands;
pub mod picker_commands;
pub mod preferences_commands;
pub mod shortcut_commands;
pub mod tray_commands;

/// Application state shared across all Tauri commands.
pub struct AppState {
    pub combo_manager: Mutex<ComboManager>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_commands_module_loads() {
        fn assert_managed_state<T: Send + Sync + 'static>() {}
        assert_managed_state::<AppState>();
    }
}
