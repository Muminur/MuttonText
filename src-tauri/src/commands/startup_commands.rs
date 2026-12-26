//! Tauri IPC command for problems that were found while the app started or later.

use tauri::State;

use super::engine_commands::EngineState;
use super::state::lock;

/// Messages for the user that were recorded during startup.
pub struct StartupState {
    pub warnings: Vec<String>,
}

impl StartupState {
    fn all_warnings(&self, engine: &EngineState) -> Vec<String> {
        let current = lock(&engine.engine).warnings();
        [self.warnings.clone(), current].concat()
    }
}

/// Returns the messages from the startup, oldest first, and then those about what
/// the engine cannot do at the moment: some problems only show up after a while.
/// The former stay available, so that a reload of the window does not lose them;
/// the frontend lets the user dismiss them.
#[tauri::command]
pub fn get_startup_warnings(
    state: State<'_, StartupState>,
    engine: State<'_, EngineState>,
) -> Vec<String> {
    state.all_warnings(&engine)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::managers::engine_manager::{EngineManager, EngineParts};
    use crate::platform::mock::MockKeyboardHook;
    use std::sync::Mutex;

    #[test]
    fn test_current_problems_follow_those_from_the_startup() {
        let hook = MockKeyboardHook::new();
        let engine = EngineState {
            engine: Mutex::new(EngineManager::with_parts(EngineParts::mock(&hook))),
        };
        let state = StartupState {
            warnings: vec!["from the startup".into()],
        };
        lock(&engine.engine).start().unwrap();
        assert_eq!(state.all_warnings(&engine), ["from the startup"]);

        hook.fail("no display");
        let warnings = state.all_warnings(&engine);
        assert_eq!(warnings.len(), 2, "{warnings:?}");
        assert_eq!(warnings[0], "from the startup");
        assert!(warnings[1].contains("no display"));

        lock(&engine.engine).start().unwrap();
        assert_eq!(state.all_warnings(&engine), ["from the startup"]);
    }
}
