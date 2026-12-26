//! Tauri IPC commands for preferences management.

use tauri::{AppHandle, State};
use tauri_plugin_autostart::ManagerExt;

use crate::managers::preferences_manager::PreferencesError;
use crate::models::preferences::Preferences;

use super::engine_commands::EngineState;
use super::error::CommandError;
use super::state::PreferencesState;

impl From<PreferencesError> for CommandError {
    fn from(err: PreferencesError) -> Self {
        match &err {
            PreferencesError::Validation(_) => CommandError {
                code: "VALIDATION_ERROR".to_string(),
                message: err.to_string(),
            },
            PreferencesError::AppAlreadyExcluded(_) => CommandError {
                code: "APP_ALREADY_EXCLUDED".to_string(),
                message: err.to_string(),
            },
            PreferencesError::Storage(_) => CommandError {
                code: "STORAGE_ERROR".to_string(),
                message: err.to_string(),
            },
        }
    }
}

/// Makes the autostart entry of the OS match the saved preference.
pub(super) fn sync_autostart(app: &AppHandle, preferences: &Preferences) {
    let autolaunch = app.autolaunch();
    if preferences.start_at_login {
        let _ = autolaunch.enable();
    } else {
        let _ = autolaunch.disable();
    }
}

#[tauri::command]
pub fn get_preferences(state: State<'_, PreferencesState>) -> Result<Preferences, CommandError> {
    state.read(|manager| manager.get().clone())
}

#[tauri::command]
pub fn update_preferences(
    preferences: Preferences,
    app: AppHandle,
    state: State<'_, PreferencesState>,
    engine_state: State<'_, EngineState>,
) -> Result<(), CommandError> {
    state.change(&engine_state, |manager| {
        manager.update_settings(preferences)
    })?;
    sync_autostart(&app, &get_preferences(state)?);
    Ok(())
}

/// Resets the preferences to the defaults and returns them.
#[tauri::command]
pub fn reset_preferences(
    app: AppHandle,
    state: State<'_, PreferencesState>,
    engine_state: State<'_, EngineState>,
) -> Result<Preferences, CommandError> {
    state.change(&engine_state, |manager| manager.reset_to_defaults())?;
    let preferences = get_preferences(state)?;
    sync_autostart(&app, &preferences);
    Ok(preferences)
}

#[tauri::command]
pub fn get_excluded_apps(state: State<'_, PreferencesState>) -> Result<Vec<String>, CommandError> {
    state.read(|manager| manager.get_excluded_apps().to_vec())
}

#[tauri::command]
pub fn add_excluded_app(
    app: String,
    state: State<'_, PreferencesState>,
    engine_state: State<'_, EngineState>,
) -> Result<(), CommandError> {
    state.change(&engine_state, |manager| manager.add_excluded_app(app))
}

#[tauri::command]
pub fn remove_excluded_app(
    app: String,
    state: State<'_, PreferencesState>,
    engine_state: State<'_, EngineState>,
) -> Result<bool, CommandError> {
    state.change(&engine_state, |manager| manager.remove_excluded_app(&app))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::preferences::{PasteMethod, Theme};

    #[test]
    fn test_preferences_serialization_roundtrip() {
        let prefs = Preferences::default();
        let json = serde_json::to_string(&prefs).unwrap();
        let deser: Preferences = serde_json::from_str(&json).unwrap();
        assert_eq!(prefs, deser);
    }

    #[test]
    fn test_preferences_error_to_command_error_validation() {
        let err = PreferencesError::Validation("bad".to_string());
        let cmd_err: CommandError = err.into();
        assert_eq!(cmd_err.code, "VALIDATION_ERROR");
    }

    #[test]
    fn test_preferences_error_to_command_error_excluded() {
        let err = PreferencesError::AppAlreadyExcluded("app".to_string());
        let cmd_err: CommandError = err.into();
        assert_eq!(cmd_err.code, "APP_ALREADY_EXCLUDED");
    }

    #[test]
    fn test_preferences_json_fields() {
        let prefs = Preferences::default();
        let json = serde_json::to_string(&prefs).unwrap();
        // Verify camelCase
        assert!(json.contains("playSound"));
        assert!(json.contains("showSystemTray"));
        assert!(json.contains("pasteMethod"));
    }

    #[test]
    fn test_paste_method_serialization() {
        let json = serde_json::to_string(&PasteMethod::Clipboard).unwrap();
        assert_eq!(json, "\"clipboard\"");
        let json = serde_json::to_string(&PasteMethod::SimulateKeystrokes).unwrap();
        assert_eq!(json, "\"simulateKeystrokes\"");
    }

    #[test]
    fn test_theme_serialization() {
        let json = serde_json::to_string(&Theme::System).unwrap();
        assert_eq!(json, "\"system\"");
        let json = serde_json::to_string(&Theme::Dark).unwrap();
        assert_eq!(json, "\"dark\"");
    }
}
