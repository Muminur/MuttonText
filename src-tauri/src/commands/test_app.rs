//! The managed state of an app for tests of the commands.

use std::sync::Mutex;

use uuid::Uuid;

use super::data_commands::BackupState;
use super::engine_commands::EngineState;
use super::error::CommandError;
use super::state::{AppState, PreferencesState};
use crate::managers::backup_manager::BackupManager;
use crate::managers::combo_manager::{ComboManager, ComboManagerError};
use crate::managers::combo_storage::ComboStorage;
use crate::managers::engine_manager::EngineManager;
use crate::managers::preferences_manager::{PreferencesError, PreferencesManager};
use crate::models::combo::Combo;
use crate::models::matching::MatchingMode;
use crate::models::preferences::Preferences;

/// An app whose files live in a temporary directory.
pub struct TestApp {
    pub dir: tempfile::TempDir,
    pub app: AppState,
    pub prefs: PreferencesState,
    pub engine: EngineState,
    pub backup: BackupState,
}

impl TestApp {
    pub fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let combos = ComboStorage::new(dir.path().join("combos.json"));
        let prefs = PreferencesManager::new(dir.path().join("preferences.json"));
        Self {
            app: AppState::new(ComboManager::new(combos).unwrap()),
            prefs: PreferencesState::new(prefs.unwrap()),
            engine: EngineState {
                engine: Mutex::new(EngineManager::new()),
            },
            backup: BackupState {
                backup_manager: Mutex::new(BackupManager::new(dir.path().join("backups"))),
            },
            dir,
        }
    }

    pub fn change<T>(
        &self,
        change: impl FnOnce(&mut ComboManager) -> Result<T, ComboManagerError>,
    ) -> Result<T, CommandError> {
        self.app.change(&self.engine, change)
    }

    pub fn change_prefs<T>(
        &self,
        change: impl FnOnce(&mut PreferencesManager) -> Result<T, PreferencesError>,
    ) -> Result<T, CommandError> {
        self.prefs.change(&self.engine, change)
    }

    /// Creates a combo that is named like its keyword.
    pub fn create(
        manager: &mut ComboManager,
        keyword: &str,
        snippet: &str,
        group_id: Uuid,
    ) -> Result<Combo, ComboManagerError> {
        let mode = MatchingMode::Strict;
        manager.create_combo(
            keyword.into(),
            keyword.into(),
            snippet.into(),
            group_id,
            mode,
            false,
        )
    }

    /// Adds a combo to the default group.
    pub fn add_combo(&self, keyword: &str, snippet: &str) -> Combo {
        let add = |m: &mut ComboManager| Self::create(m, keyword, snippet, m.default_group().id);
        self.change(add).unwrap()
    }

    pub fn set_prefs(&self, prefs: Preferences) {
        self.change_prefs(|m| m.update(prefs)).unwrap();
    }

    pub fn prefs_on_disk(&self) -> Preferences {
        PreferencesManager::load(&self.dir.path().join("preferences.json")).unwrap()
    }

    pub fn keywords(&self) -> Vec<String> {
        let combos = self.app.read(|m| m.get_all_combos()).unwrap();
        combos.into_iter().map(|c| c.keyword).collect()
    }

    pub fn keywords_on_disk(&self) -> Vec<String> {
        let storage = ComboStorage::new(self.dir.path().join("combos.json"));
        let library = storage.load().unwrap();
        library.combos.into_iter().map(|c| c.keyword).collect()
    }

    /// Returns what the engine would insert for `typed` in the application `app`.
    pub fn expand(&self, typed: &str, app: Option<&str>) -> Option<String> {
        let engine = self.engine.engine.lock().unwrap();
        engine.match_for_testing(typed, app)
    }
}
