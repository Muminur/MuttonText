//! Tauri IPC command handlers.

pub mod combo_commands;
#[cfg(test)]
mod contract_tests;
pub mod data_commands;
pub mod engine_commands;
pub mod error;
pub mod group_commands;
pub mod picker_commands;
pub mod preferences_commands;
pub mod shortcut_commands;
pub mod startup_commands;
pub mod state;
#[cfg(test)]
mod test_app;
pub mod tray_commands;

pub use state::{AppState, PreferencesState};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_commands_module_loads() {
        fn assert_managed_state<T: Send + Sync + 'static>() {}
        assert_managed_state::<AppState>();
        assert_managed_state::<PreferencesState>();
    }
}
