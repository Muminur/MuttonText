//! Tauri IPC commands for expansion engine control.

use serde::Serialize;
use tauri::{State, WindowEvent};

use super::error::CommandError;
use super::state::lock;
use crate::managers::engine_manager::{EngineError, EngineManager, EngineStatus};

/// Shared state for the expansion engine.
pub struct EngineState {
    pub engine: std::sync::Mutex<EngineManager>,
}

impl EngineState {
    /// Has to be called for the events of all windows, see
    /// `EngineManager::set_own_window_focused`.
    pub fn on_window_event(&self, label: &str, event: &WindowEvent) {
        let is_focused = match event {
            WindowEvent::Focused(is_focused) => *is_focused,
            WindowEvent::Destroyed => false,
            _ => return,
        };
        lock(&self.engine).set_own_window_focused(label, is_focused);
    }

    /// Has to be called before any window can get the focus, see
    /// `EngineManager::set_window_check`.
    pub fn set_window_check<F>(&self, is_focused: F)
    where
        F: Fn(&str) -> bool + Send + Sync + 'static,
    {
        lock(&self.engine).set_window_check(is_focused);
    }

    /// Runs a command and returns the status after it. `what` is for the message if
    /// it fails.
    fn run(
        &self,
        what: &str,
        command: fn(&EngineManager) -> Result<(), EngineError>,
    ) -> Result<EngineStatusResponse, CommandError> {
        let engine = lock(&self.engine);
        command(&engine)
            .and_then(|()| engine.status())
            .map(|status| EngineStatusResponse::new(status, engine.supports_exclusions()))
            .map_err(|e| CommandError {
                code: "ENGINE_ERROR".to_string(),
                message: format!("Failed to {what}: {e}"),
            })
    }
}

/// Status response for the engine.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineStatusResponse {
    /// "stopped", "running", "paused" or "failed"
    pub status: String,
    pub is_running: bool,
    pub is_paused: bool,
    /// Why the engine does not work, if it has failed.
    pub reason: Option<String>,
    /// Whether applications can be excluded on this platform.
    pub exclusions_supported: bool,
}

impl EngineStatusResponse {
    fn new(status: EngineStatus, exclusions_supported: bool) -> Self {
        let name = match status {
            EngineStatus::Stopped => "stopped",
            EngineStatus::Running => "running",
            EngineStatus::Paused => "paused",
            EngineStatus::Failed(_) => "failed",
        };
        Self {
            status: name.to_string(),
            is_running: matches!(status, EngineStatus::Running | EngineStatus::Paused),
            is_paused: status == EngineStatus::Paused,
            reason: match status {
                EngineStatus::Failed(reason) => Some(reason),
                _ => None,
            },
            exclusions_supported,
        }
    }
}

/// Starts the expansion engine.
#[tauri::command]
pub fn start_engine(state: State<EngineState>) -> Result<EngineStatusResponse, CommandError> {
    state.run("start engine", |engine| engine.start())
}

/// Stops the expansion engine.
#[tauri::command]
pub fn stop_engine(state: State<EngineState>) -> Result<EngineStatusResponse, CommandError> {
    state.run("stop engine", |engine| engine.stop())
}

/// Restarts the expansion engine.
#[tauri::command]
pub fn restart_engine(state: State<EngineState>) -> Result<EngineStatusResponse, CommandError> {
    state.run("restart engine", |engine| engine.restart())
}

/// Pauses the expansion engine.
#[tauri::command]
pub fn pause_engine(state: State<EngineState>) -> Result<EngineStatusResponse, CommandError> {
    state.run("pause engine", |engine| engine.pause())
}

/// Resumes the expansion engine.
#[tauri::command]
pub fn resume_engine(state: State<EngineState>) -> Result<EngineStatusResponse, CommandError> {
    state.run("resume engine", |engine| engine.resume())
}

/// Check if accessibility permission is granted (macOS only).
/// Returns true on non-macOS platforms.
#[tauri::command]
pub fn check_accessibility() -> bool {
    #[cfg(target_os = "macos")]
    {
        use crate::platform::{check_accessibility_permission, PermissionStatus};
        check_accessibility_permission() == PermissionStatus::Granted
    }
    #[cfg(not(target_os = "macos"))]
    {
        true
    }
}

/// Request accessibility permission (macOS only).
/// Shows the system prompt dialog and opens System Settings.
#[tauri::command]
pub fn request_accessibility() {
    #[cfg(target_os = "macos")]
    {
        use crate::platform::request_accessibility_permission;
        let _ = request_accessibility_permission();
    }
}

/// Gets the current engine status.
#[tauri::command]
pub fn get_engine_status(state: State<EngineState>) -> Result<EngineStatusResponse, CommandError> {
    state.run("get engine status", |_| Ok(()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::managers::engine_manager::EngineParts;
    use crate::models::combo::ComboBuilder;
    use crate::platform::keyboard_hook::{Key, KeyEvent, KeyEventType, Modifiers};
    use crate::platform::mock::{MockFocusDetector, MockKeyboardHook};
    use std::sync::mpsc::channel;
    use std::sync::Mutex;
    use std::time::Duration;

    #[test]
    fn test_nothing_is_expanded_while_a_window_has_the_focus() {
        let hook = MockKeyboardHook::new();
        let mut engine = EngineManager::with_parts(EngineParts::mock(&hook));
        let (sender, used) = channel();
        engine.on_combo_used(move |id| sender.send(id).unwrap());
        let sig = ComboBuilder::new().keyword("sig").snippet("Bye").build();
        engine.load_combos(&[sig.unwrap()]).unwrap();
        engine.start().unwrap();
        let state = EngineState {
            engine: Mutex::new(engine),
        };
        let type_keyword = || {
            for c in "sig".chars() {
                let key = KeyEvent::new(Key::Char(c), KeyEventType::Press, Modifiers::default());
                hook.inject_event(key);
            }
        };

        state.on_window_event("main", &WindowEvent::Focused(true));
        state.on_window_event("main", &WindowEvent::Moved(Default::default()));
        type_keyword();
        assert!(used.recv_timeout(Duration::from_millis(100)).is_err());
        // A window that is closed may not lose the focus first.
        state.on_window_event("main", &WindowEvent::Destroyed);
        type_keyword();
        assert!(used.recv_timeout(Duration::from_secs(20)).is_ok());
    }

    #[test]
    fn test_status_after_each_command() {
        let hook = MockKeyboardHook::new();
        let focus = MockFocusDetector::new();
        let state = EngineState {
            engine: Mutex::new(EngineManager::with_parts(EngineParts {
                focus_detector: Box::new(focus.clone()),
                ..EngineParts::mock(&hook)
            })),
        };
        let status = |response: Result<EngineStatusResponse, CommandError>| {
            let response = response.unwrap();
            assert_eq!(response.reason, None);
            assert!(response.exclusions_supported);
            (response.status, response.is_running, response.is_paused)
        };
        let get = || state.run("get engine status", |_| Ok(()));

        assert_eq!(status(get()), ("stopped".into(), false, false));
        let error = state.run("pause engine", |e| e.pause()).unwrap_err();
        assert_eq!(error.code, "ENGINE_ERROR");
        assert!(error.message.starts_with("Failed to pause engine: "));

        let started = state.run("start engine", |e| e.start());
        assert_eq!(status(started), ("running".into(), true, false));
        let paused = state.run("pause engine", |e| e.pause());
        assert_eq!(status(paused), ("paused".into(), true, true));

        hook.fail("no display");
        focus.set_unsupported();
        let failed = serde_json::to_value(get().unwrap()).unwrap();
        let expected = serde_json::json!({
            "status": "failed",
            "isRunning": false,
            "isPaused": false,
            "reason": "no display",
            "exclusionsSupported": false,
        });
        assert_eq!(failed, expected);
    }
}
