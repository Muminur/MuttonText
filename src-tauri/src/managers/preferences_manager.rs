//! High-level preferences management with validation and convenience methods.

use std::path::{Path, PathBuf};

use thiserror::Error;

use crate::managers::preferences_storage::PreferencesStorage;
use crate::managers::storage::StorageError;
use crate::managers::update_manager::UpdateManager;
use crate::models::preferences::{normalize_excluded_apps, Preferences};

/// Highest accepted value of `Preferences::max_backups`.
pub(crate) const MAX_BACKUPS_LIMIT: u32 = 1000;

/// Errors from preferences management operations.
#[derive(Debug, Error)]
pub enum PreferencesError {
    #[error("Storage error: {0}")]
    Storage(#[from] StorageError),

    #[error("Validation error: {0}")]
    Validation(String),

    #[error("App already excluded: {0}")]
    AppAlreadyExcluded(String),
}

/// Manages user preferences with load/save/validation.
///
/// Every change is saved before it takes effect in memory, so a failed save
/// changes nothing.
pub struct PreferencesManager {
    preferences: Preferences,
    storage: PreferencesStorage,
}

impl PreferencesManager {
    /// Creates a new manager, loading from `storage_path` or using defaults.
    pub fn new(storage_path: PathBuf) -> Result<Self, PreferencesError> {
        let storage = PreferencesStorage::new(storage_path);
        Ok(Self::with_preferences(storage.load()?, storage))
    }

    /// Creates a manager for preferences that have already been loaded.
    pub fn with_preferences(preferences: Preferences, storage: PreferencesStorage) -> Self {
        Self {
            preferences,
            storage,
        }
    }

    /// Returns a reference to the current preferences.
    pub fn get(&self) -> &Preferences {
        &self.preferences
    }

    /// Updates preferences after validation and saves to disk.
    pub fn update(&mut self, mut prefs: Preferences) -> Result<(), PreferencesError> {
        prefs.excluded_apps = normalize_excluded_apps(prefs.excluded_apps);
        Self::validate(&prefs)?;
        self.save_and_use(prefs)
    }

    /// Saves the settings that the user has made. Like `update`, but what is not
    /// a setting stays as it is.
    pub fn update_settings(&mut self, prefs: Preferences) -> Result<(), PreferencesError> {
        self.update(Preferences {
            skipped_update_version: self.preferences.skipped_update_version.clone(),
            ..prefs
        })
    }

    /// Remembers a release that the user does not want to be told about any more.
    pub fn skip_update_version(&mut self, version: String) -> Result<(), PreferencesError> {
        const MAX_VERSION_SIZE: usize = 100;
        if version.len() > MAX_VERSION_SIZE || UpdateManager::parse_version(&version).is_err() {
            return Err(PreferencesError::Validation(
                "Only a version like 1.2.3 can be skipped".to_string(),
            ));
        }
        self.save_and_use(Preferences {
            skipped_update_version: Some(version),
            ..self.preferences.clone()
        })
    }

    /// Saves current preferences to disk.
    pub fn save(&self) -> Result<(), PreferencesError> {
        Ok(self.storage.save(&self.preferences)?)
    }

    /// Saves `prefs` and only then makes them the current ones. They are not
    /// validated: use `update` for anything that comes from the user.
    pub(crate) fn save_and_use(&mut self, prefs: Preferences) -> Result<(), PreferencesError> {
        self.storage.save(&prefs)?;
        self.preferences = prefs;
        Ok(())
    }

    /// Loads preferences from the given path, returning defaults if not found.
    pub fn load(path: &Path) -> Result<Preferences, PreferencesError> {
        Ok(PreferencesStorage::new(path.to_path_buf()).load()?)
    }

    /// Resets preferences to defaults and saves.
    pub fn reset_to_defaults(&mut self) -> Result<(), PreferencesError> {
        self.save_and_use(Preferences::default())
    }

    /// Returns the list of excluded application names.
    pub fn get_excluded_apps(&self) -> &[String] {
        &self.preferences.excluded_apps
    }

    /// Adds an app to the exclusion list. Returns error if already present.
    pub fn add_excluded_app(&mut self, app: String) -> Result<(), PreferencesError> {
        const MAX_EXCLUDED_APPS: usize = 100;
        let app = app.trim();
        if app.is_empty() {
            return Err(PreferencesError::Validation(
                "Application name must not be empty".to_string(),
            ));
        }
        let mut prefs = self.preferences.clone();
        if prefs.excluded_apps.len() >= MAX_EXCLUDED_APPS {
            return Err(PreferencesError::Validation(
                "Maximum of 100 excluded apps reached".to_string(),
            ));
        }
        if prefs.excluded_apps.iter().any(|a| is_same_app(a, app)) {
            return Err(PreferencesError::AppAlreadyExcluded(app.to_string()));
        }
        prefs.excluded_apps.push(app.to_string());
        self.save_and_use(prefs)
    }

    /// Removes an app from the exclusion list. Returns whether it was found.
    pub fn remove_excluded_app(&mut self, app: &str) -> Result<bool, PreferencesError> {
        let mut prefs = self.preferences.clone();
        prefs.excluded_apps.retain(|a| !is_same_app(a, app));
        if prefs.excluded_apps.len() == self.preferences.excluded_apps.len() {
            return Ok(false);
        }
        self.save_and_use(prefs)?;
        Ok(true)
    }

    /// Validates preferences values.
    fn validate(prefs: &Preferences) -> Result<(), PreferencesError> {
        if prefs.backup_interval_hours == 0 {
            return Err(PreferencesError::Validation(
                "Backup interval must be greater than 0".to_string(),
            ));
        }
        if prefs.backup_interval_hours > 8760 {
            return Err(PreferencesError::Validation(
                "Backup interval cannot exceed 8760 hours (1 year)".to_string(),
            ));
        }
        if prefs.max_backups == 0 {
            return Err(PreferencesError::Validation(
                "Max backups must be greater than 0".to_string(),
            ));
        }
        if prefs.max_backups > MAX_BACKUPS_LIMIT {
            return Err(PreferencesError::Validation(
                "Max backups cannot exceed 1000".to_string(),
            ));
        }
        Ok(())
    }
}

/// Exclusions are matched without regard to case.
fn is_same_app(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_new_returns_defaults_when_no_file() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("prefs.json");
        let mgr = PreferencesManager::new(path).unwrap();
        assert!(mgr.get().enabled);
    }

    #[test]
    fn test_save_and_load_roundtrip() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("prefs.json");
        let mgr = PreferencesManager::new(path.clone()).unwrap();
        mgr.save().unwrap();

        let loaded = PreferencesManager::load(&path).unwrap();
        assert_eq!(*mgr.get(), loaded);
    }

    /// The version comes from the network by way of the window.
    #[test]
    fn test_only_a_version_can_be_skipped() {
        let tmp = tempfile::tempdir().unwrap();
        let mut mgr = PreferencesManager::new(tmp.path().join("prefs.json")).unwrap();
        let too_long = format!("1.2.3-{}", "x".repeat(1_000));
        for version in ["", "latest", "1.2", "<b>1.2.3</b>", too_long.as_str()] {
            let result = mgr.skip_update_version(version.to_string());
            assert!(
                matches!(result, Err(PreferencesError::Validation(_))),
                "{version:?}: {result:?}"
            );
        }
        assert_eq!(mgr.get().skipped_update_version, None);
        for version in ["1.2.3", "v1.2.3", "1.2.3-beta.1"] {
            mgr.skip_update_version(version.to_string()).unwrap();
            assert_eq!(mgr.get().skipped_update_version.as_deref(), Some(version));
        }
    }

    #[test]
    fn test_update_saves_to_disk() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("prefs.json");
        let mut mgr = PreferencesManager::new(path.clone()).unwrap();

        let prefs = Preferences {
            play_sound: true,
            ..Default::default()
        };
        mgr.update(prefs).unwrap();

        let loaded = PreferencesManager::load(&path).unwrap();
        assert!(loaded.play_sound);
    }

    #[test]
    fn test_update_rejects_zero_backup_interval() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("prefs.json");
        let mut mgr = PreferencesManager::new(path).unwrap();

        let prefs = Preferences {
            backup_interval_hours: 0,
            ..Default::default()
        };
        let result = mgr.update(prefs);
        assert!(result.is_err());
    }

    #[test]
    fn test_update_rejects_zero_max_backups() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("prefs.json");
        let mut mgr = PreferencesManager::new(path).unwrap();

        let prefs = Preferences {
            max_backups: 0,
            ..Default::default()
        };
        let result = mgr.update(prefs);
        assert!(result.is_err());
    }

    #[test]
    fn test_reset_to_defaults() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("prefs.json");
        let mut mgr = PreferencesManager::new(path).unwrap();

        let prefs = Preferences {
            play_sound: true,
            max_backups: 99,
            ..Default::default()
        };
        mgr.update(prefs).unwrap();

        mgr.reset_to_defaults().unwrap();
        assert!(!mgr.get().play_sound);
        assert_eq!(mgr.get().max_backups, 10);
    }

    #[test]
    fn test_excluded_apps_crud() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("prefs.json");
        let mut mgr = PreferencesManager::new(path).unwrap();

        assert!(mgr.get_excluded_apps().is_empty());

        mgr.add_excluded_app("1password".to_string()).unwrap();
        assert_eq!(mgr.get_excluded_apps(), &["1password"]);

        mgr.add_excluded_app("keepass".to_string()).unwrap();
        assert_eq!(mgr.get_excluded_apps().len(), 2);

        // Duplicate should fail
        let result = mgr.add_excluded_app("1password".to_string());
        assert!(result.is_err());

        let removed = mgr.remove_excluded_app("1password").unwrap();
        assert!(removed);
        assert_eq!(mgr.get_excluded_apps(), &["keepass"]);

        let removed = mgr.remove_excluded_app("nonexistent").unwrap();
        assert!(!removed);
    }

    #[test]
    fn test_load_nonexistent_returns_defaults() {
        let path = Path::new("/tmp/does_not_exist_muttontext_test.json");
        let prefs = PreferencesManager::load(path).unwrap();
        assert_eq!(prefs, Preferences::default());
    }

    #[test]
    fn test_preferences_error_display() {
        let err = PreferencesError::Validation("bad".to_string());
        assert!(format!("{err}").contains("bad"));

        let err = PreferencesError::AppAlreadyExcluded("app".to_string());
        assert!(format!("{err}").contains("app"));
    }

    // ── Saving ───────────────────────────────────────────────────

    #[test]
    fn test_save_writes_a_versioned_file_and_nothing_else() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("preferences.json");
        let mut mgr = PreferencesManager::new(path.clone()).unwrap();
        mgr.update(Preferences::default()).unwrap();

        let json: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        assert_eq!(json["schemaVersion"], 1);
        assert_eq!(json["maxBackups"], 10);
        assert_eq!(std::fs::read_dir(tmp.path()).unwrap().count(), 1);
    }

    #[test]
    fn test_nothing_changes_in_memory_when_saving_fails() {
        // The parent "directory" of the file is a file.
        let tmp = tempfile::tempdir().unwrap();
        let blocker = tmp.path().join("blocker");
        let mut mgr = PreferencesManager::new(blocker.join("preferences.json")).unwrap();
        let original = Preferences {
            play_sound: true,
            excluded_apps: vec!["code".into()],
            ..Default::default()
        };
        mgr.update(original.clone()).unwrap();
        std::fs::remove_dir_all(&blocker).unwrap();
        std::fs::write(&blocker, "").unwrap();

        assert!(mgr.update(Preferences::default()).is_err());
        assert_eq!(*mgr.get(), original);
        assert!(mgr.add_excluded_app("gedit".into()).is_err());
        assert_eq!(*mgr.get(), original);
        assert!(mgr.remove_excluded_app("code").is_err());
        assert_eq!(*mgr.get(), original);
        assert!(mgr.reset_to_defaults().is_err());
        assert_eq!(*mgr.get(), original);
    }

    // ── Excluded Apps Rules ──────────────────────────────────────

    #[test]
    fn test_add_excluded_app_rejects_blank_names() {
        let tmp = tempfile::tempdir().unwrap();
        let mut mgr = PreferencesManager::new(tmp.path().join("prefs.json")).unwrap();
        for blank in ["", "  ", "\t\n"] {
            let result = mgr.add_excluded_app(blank.to_string());
            assert!(
                matches!(result, Err(PreferencesError::Validation(_))),
                "{blank:?}: {result:?}"
            );
        }
        assert!(mgr.get_excluded_apps().is_empty());
    }

    #[test]
    fn test_excluded_apps_are_trimmed_and_unique_without_regard_to_case() {
        let tmp = tempfile::tempdir().unwrap();
        let mut mgr = PreferencesManager::new(tmp.path().join("prefs.json")).unwrap();

        mgr.add_excluded_app(" KeePassXC ".to_string()).unwrap();
        assert_eq!(mgr.get_excluded_apps(), ["KeePassXC"]);
        assert!(matches!(
            mgr.add_excluded_app("keepassxc".to_string()),
            Err(PreferencesError::AppAlreadyExcluded(_))
        ));
        assert!(mgr.remove_excluded_app("KEEPASSXC ").unwrap());
        assert!(mgr.get_excluded_apps().is_empty());
    }

    #[test]
    fn test_update_cleans_up_excluded_apps() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("prefs.json");
        let mut mgr = PreferencesManager::new(path.clone()).unwrap();
        mgr.update(Preferences {
            excluded_apps: vec!["".into(), " code".into(), "Code".into()],
            ..Default::default()
        })
        .unwrap();
        assert_eq!(mgr.get_excluded_apps(), ["code"]);
        let on_disk = std::fs::read_to_string(path).unwrap();
        assert!(!on_disk.contains("Code"), "{on_disk}");
    }

    // ── Excluded Apps Limit ──────────────────────────────────────

    #[test]
    fn test_add_excluded_app_max_limit() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("prefs.json");
        let mut mgr = PreferencesManager::new(path).unwrap();

        // Add 100 apps (the limit)
        for i in 0..100 {
            mgr.add_excluded_app(format!("app{}", i)).unwrap();
        }

        // The 101st should fail
        let result = mgr.add_excluded_app("app101".to_string());
        assert!(result.is_err());
        match result.unwrap_err() {
            PreferencesError::Validation(msg) => {
                assert!(msg.contains("100 excluded apps"));
            }
            _ => panic!("Expected Validation error"),
        }
    }

    // ── Preferences Bounds ───────────────────────────────────────

    #[test]
    fn test_update_rejects_excessive_backup_interval() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("prefs.json");
        let mut mgr = PreferencesManager::new(path).unwrap();

        let prefs = Preferences {
            backup_interval_hours: 8761, // Exceeds 8760 (1 year)
            ..Default::default()
        };
        let result = mgr.update(prefs);
        assert!(result.is_err());
        match result.unwrap_err() {
            PreferencesError::Validation(msg) => {
                assert!(msg.contains("8760"));
            }
            _ => panic!("Expected Validation error"),
        }
    }

    #[test]
    fn test_update_rejects_excessive_max_backups() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("prefs.json");
        let mut mgr = PreferencesManager::new(path).unwrap();

        let prefs = Preferences {
            max_backups: 1001, // Exceeds 1000
            ..Default::default()
        };
        let result = mgr.update(prefs);
        assert!(result.is_err());
        match result.unwrap_err() {
            PreferencesError::Validation(msg) => {
                assert!(msg.contains("1000"));
            }
            _ => panic!("Expected Validation error"),
        }
    }

    #[test]
    fn test_update_accepts_max_valid_values() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("prefs.json");
        let mut mgr = PreferencesManager::new(path).unwrap();

        let prefs = Preferences {
            backup_interval_hours: 8760, // Exactly at limit
            max_backups: 1000,           // Exactly at limit
            ..Default::default()
        };
        let result = mgr.update(prefs);
        assert!(result.is_ok());
    }

    // ── Per-Field Save/Load Roundtrip ───────────────────────────────

    #[test]
    fn test_every_field_save_load_roundtrip() {
        use crate::models::matching::MatchingMode;
        use crate::models::preferences::{PasteMethod, Theme};

        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("prefs.json");
        let mut mgr = PreferencesManager::new(path.clone()).unwrap();

        let custom = Preferences {
            enabled: false,
            play_sound: true,
            show_system_tray: false,
            start_at_login: true,
            start_minimized: true,
            default_matching_mode: MatchingMode::Loose,
            default_case_sensitive: true,
            combo_trigger_shortcut: "Ctrl+Shift+E".to_string(),
            picker_shortcut: "Ctrl+Alt+P".to_string(),
            paste_method: PasteMethod::SimulateKeystrokes,
            theme: Theme::Dark,
            backup_enabled: false,
            backup_interval_hours: 48,
            max_backups: 25,
            auto_check_updates: false,
            excluded_apps: vec!["1password".to_string(), "keepass".to_string()],
            skipped_update_version: Some("9.9.9".to_string()),
        };
        mgr.update(custom.clone()).unwrap();

        let loaded = PreferencesManager::load(&path).unwrap();
        assert!(!loaded.enabled);
        assert!(loaded.play_sound);
        assert!(!loaded.show_system_tray);
        assert!(loaded.start_at_login);
        assert!(loaded.start_minimized);
        assert_eq!(loaded.default_matching_mode, MatchingMode::Loose);
        assert!(loaded.default_case_sensitive);
        assert_eq!(loaded.combo_trigger_shortcut, "Ctrl+Shift+E");
        assert_eq!(loaded.picker_shortcut, "Ctrl+Alt+P");
        assert_eq!(loaded.paste_method, PasteMethod::SimulateKeystrokes);
        assert_eq!(loaded.theme, Theme::Dark);
        assert!(!loaded.backup_enabled);
        assert_eq!(loaded.backup_interval_hours, 48);
        assert_eq!(loaded.max_backups, 25);
        assert!(!loaded.auto_check_updates);
        assert_eq!(loaded.excluded_apps, vec!["1password", "keepass"]);
    }

    #[test]
    fn test_paste_method_xdotool_type_roundtrip() {
        use crate::models::preferences::PasteMethod;

        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("prefs.json");
        let mut mgr = PreferencesManager::new(path.clone()).unwrap();

        let prefs = Preferences {
            paste_method: PasteMethod::XdotoolType,
            ..Default::default()
        };
        mgr.update(prefs).unwrap();

        let loaded = PreferencesManager::load(&path).unwrap();
        assert_eq!(loaded.paste_method, PasteMethod::XdotoolType);
    }

    #[test]
    fn test_theme_variants_roundtrip() {
        use crate::models::preferences::Theme;

        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("prefs.json");
        let mut mgr = PreferencesManager::new(path.clone()).unwrap();

        for theme in [Theme::System, Theme::Light, Theme::Dark] {
            let prefs = Preferences {
                theme,
                ..Default::default()
            };
            mgr.update(prefs).unwrap();

            let loaded = PreferencesManager::load(&path).unwrap();
            assert_eq!(loaded.theme, theme, "Theme {:?} failed roundtrip", theme);
        }
    }

    #[test]
    fn test_paste_method_variants_roundtrip() {
        use crate::models::preferences::PasteMethod;

        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("prefs.json");
        let mut mgr = PreferencesManager::new(path.clone()).unwrap();

        for method in [
            PasteMethod::Clipboard,
            PasteMethod::SimulateKeystrokes,
            PasteMethod::XdotoolType,
        ] {
            let prefs = Preferences {
                paste_method: method,
                ..Default::default()
            };
            mgr.update(prefs).unwrap();

            let loaded = PreferencesManager::load(&path).unwrap();
            assert_eq!(
                loaded.paste_method, method,
                "PasteMethod {:?} failed roundtrip",
                method
            );
        }
    }

    #[test]
    fn test_matching_mode_variants_roundtrip() {
        use crate::models::matching::MatchingMode;

        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("prefs.json");
        let mut mgr = PreferencesManager::new(path.clone()).unwrap();

        for mode in [MatchingMode::Strict, MatchingMode::Loose] {
            let prefs = Preferences {
                default_matching_mode: mode,
                ..Default::default()
            };
            mgr.update(prefs).unwrap();

            let loaded = PreferencesManager::load(&path).unwrap();
            assert_eq!(
                loaded.default_matching_mode, mode,
                "MatchingMode {:?} failed roundtrip",
                mode
            );
        }
    }

    #[test]
    fn test_defaults_are_correct() {
        use crate::models::matching::MatchingMode;
        use crate::models::preferences::{PasteMethod, Theme};

        let prefs = Preferences::default();
        assert!(prefs.enabled);
        assert!(!prefs.play_sound);
        assert!(prefs.show_system_tray);
        assert!(!prefs.start_at_login);
        assert!(!prefs.start_minimized);
        assert_eq!(prefs.default_matching_mode, MatchingMode::Strict);
        assert!(!prefs.default_case_sensitive);
        assert_eq!(prefs.combo_trigger_shortcut, "");
        assert_eq!(prefs.picker_shortcut, "Ctrl+Shift+Space");
        assert_eq!(prefs.paste_method, PasteMethod::default());
        assert_eq!(prefs.theme, Theme::System);
        assert!(prefs.backup_enabled);
        assert_eq!(prefs.backup_interval_hours, 24);
        assert_eq!(prefs.max_backups, 10);
        assert!(prefs.auto_check_updates);
        assert!(prefs.excluded_apps.is_empty());
    }

    #[test]
    fn test_reset_restores_all_fields() {
        use crate::models::matching::MatchingMode;
        use crate::models::preferences::{PasteMethod, Theme};

        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("prefs.json");
        let mut mgr = PreferencesManager::new(path).unwrap();

        let custom = Preferences {
            enabled: false,
            play_sound: true,
            show_system_tray: false,
            start_at_login: true,
            start_minimized: true,
            default_matching_mode: MatchingMode::Loose,
            default_case_sensitive: true,
            combo_trigger_shortcut: "Ctrl+X".to_string(),
            picker_shortcut: "Alt+P".to_string(),
            paste_method: PasteMethod::XdotoolType,
            theme: Theme::Dark,
            backup_enabled: false,
            backup_interval_hours: 72,
            max_backups: 50,
            auto_check_updates: false,
            excluded_apps: vec!["app1".to_string()],
            skipped_update_version: Some("9.9.9".to_string()),
        };
        mgr.update(custom).unwrap();

        mgr.reset_to_defaults().unwrap();

        let prefs = mgr.get();
        assert_eq!(*prefs, Preferences::default());
    }
}
