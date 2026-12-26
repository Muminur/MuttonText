//! Persistence for user preferences in `preferences.json`.

use std::path::PathBuf;

use serde::Deserialize;
use serde_json::Value;

use crate::models::preferences::{normalize_excluded_apps, Preferences};

use super::storage::StorageError;
use super::versioned_file::VersionedFile;

/// Current schema version for the preferences on-disk format.
const CURRENT_SCHEMA_VERSION: u32 = 1;

/// Manages loading and saving user preferences to disk.
pub struct PreferencesStorage {
    file: VersionedFile,
}

impl PreferencesStorage {
    /// Creates a new `PreferencesStorage` that reads from and writes to `path`.
    pub fn new(path: PathBuf) -> Self {
        Self {
            file: VersionedFile::new(path, CURRENT_SCHEMA_VERSION, migrate_preferences_step),
        }
    }

    /// Loads preferences from disk, upgrading older formats.
    ///
    /// If the file does not exist, returns `Preferences::default()`.
    pub fn load(&self) -> Result<Preferences, StorageError> {
        let preferences = self.file.load_with(parse_preferences)?;
        let mut preferences = preferences.unwrap_or_else(|| {
            tracing::info!("Preferences file not found, using defaults");
            Preferences::default()
        });
        preferences.excluded_apps = normalize_excluded_apps(preferences.excluded_apps);
        Ok(preferences)
    }

    /// The preferences in the loaded file that have an unusable value, each with
    /// the reason. They have their defaults now.
    pub fn left_out(&self) -> Vec<String> {
        self.file.left_out()
    }

    /// Copies a file from which something was left out. Returns the copy's path.
    pub fn keep_damaged_copy(&self) -> Result<PathBuf, StorageError> {
        self.file.keep_damaged_copy()
    }

    /// The format version of the loaded file if it is newer than this build.
    pub fn newer_version(&self) -> Option<u32> {
        self.file.newer_version()
    }

    /// Renames a file that cannot be read. Returns its new path.
    pub fn move_aside(&self) -> Result<PathBuf, StorageError> {
        self.file.move_aside()
    }

    /// Saves preferences to disk atomically.
    pub fn save(&self, prefs: &Preferences) -> Result<(), StorageError> {
        self.file.save(prefs)
    }
}

/// Reads preferences. One with an unusable value, such as a theme of a newer
/// version, gets its default; the others are kept.
fn parse_preferences(
    json: Value,
    left_out: &mut Vec<String>,
) -> Result<Preferences, serde_json::Error> {
    if let Ok(preferences) = Preferences::deserialize(&json) {
        return Ok(preferences);
    }
    let mut usable = json.clone();
    if let Some(fields) = usable.as_object_mut() {
        // Every field may be missing, so each can be checked on its own.
        fields.retain(|field, value| {
            let result = Preferences::deserialize(serde_json::json!({ field: value }));
            result
                .map_err(|e| left_out.push(format!("{field}: {e}")))
                .is_ok()
        });
    }
    serde_json::from_value(usable)
}

/// Performs a single preferences migration step.
fn migrate_preferences_step(_value: Value, version: u32) -> Result<Value, StorageError> {
    // No migrations exist yet. When one is added, match on `version` here, e.g.:
    // 1 => migrate_v1_to_v2(value),
    Err(StorageError::MigrationFailed(format!(
        "No preferences migration from version {version} to {}",
        version + 1
    )))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::managers::versioned_file::SCHEMA_VERSION_KEY;
    use std::fs;

    #[test]
    fn test_save_and_load_roundtrip() {
        let tmp = tempfile::tempdir().expect("create temp dir");
        let path = tmp.path().join("preferences.json");
        let storage = PreferencesStorage::new(path);

        let prefs = Preferences::default();
        storage.save(&prefs).expect("save");
        let loaded = storage.load().expect("load");

        assert_eq!(loaded.enabled, prefs.enabled);
        assert_eq!(loaded.theme, prefs.theme);
        assert_eq!(loaded.max_backups, prefs.max_backups);
    }

    #[test]
    fn test_load_nonexistent_returns_default() {
        let tmp = tempfile::tempdir().expect("create temp dir");
        let path = tmp.path().join("no_such_file.json");
        let storage = PreferencesStorage::new(path);

        let loaded = storage.load().expect("load default");
        assert!(loaded.enabled);
    }

    #[test]
    fn test_save_creates_parent_directories() {
        let tmp = tempfile::tempdir().expect("create temp dir");
        let path = tmp.path().join("nested").join("preferences.json");
        let storage = PreferencesStorage::new(path.clone());

        storage.save(&Preferences::default()).expect("save");
        assert!(path.exists());
    }

    #[test]
    fn test_saved_json_contains_schema_version() {
        let tmp = tempfile::tempdir().expect("create temp dir");
        let path = tmp.path().join("preferences.json");
        let storage = PreferencesStorage::new(path.clone());

        storage.save(&Preferences::default()).expect("save");

        let content = fs::read_to_string(&path).expect("read");
        let json: Value = serde_json::from_str(&content).expect("parse");
        assert_eq!(
            json.get(SCHEMA_VERSION_KEY).and_then(|v| v.as_u64()),
            Some(CURRENT_SCHEMA_VERSION as u64)
        );
    }

    #[test]
    fn test_saved_json_is_pretty_printed() {
        let tmp = tempfile::tempdir().expect("create temp dir");
        let path = tmp.path().join("preferences.json");
        let storage = PreferencesStorage::new(path.clone());

        storage.save(&Preferences::default()).expect("save");

        let content = fs::read_to_string(&path).expect("read");
        assert!(content.contains('\n'));
    }

    #[test]
    fn test_custom_preferences_roundtrip() {
        let tmp = tempfile::tempdir().expect("create temp dir");
        let path = tmp.path().join("preferences.json");
        let storage = PreferencesStorage::new(path);

        let prefs = Preferences {
            play_sound: true,
            max_backups: 42,
            excluded_apps: vec!["keepass".to_string()],
            ..Default::default()
        };

        storage.save(&prefs).expect("save");
        let loaded = storage.load().expect("load");

        assert!(loaded.play_sound);
        assert_eq!(loaded.max_backups, 42);
        assert_eq!(loaded.excluded_apps, vec!["keepass".to_string()]);
    }

    #[test]
    fn test_no_tmp_file_remains_after_save() {
        let tmp = tempfile::tempdir().expect("create temp dir");
        let path = tmp.path().join("preferences.json");
        let storage = PreferencesStorage::new(path.clone());

        storage.save(&Preferences::default()).expect("save");
        assert!(!path.with_extension("tmp").exists());
    }

    #[test]
    fn test_load_ignores_blank_and_duplicate_excluded_apps() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("preferences.json");
        fs::write(&path, r#"{ "excludedApps": ["", " ", "Code ", "code"] }"#).unwrap();
        let loaded = PreferencesStorage::new(path).load().unwrap();
        assert_eq!(loaded.excluded_apps, ["Code"]);
    }

    #[test]
    fn test_load_file_of_version_0_6_3() {
        // Written without a schema version.
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("preferences.json");
        let json = include_str!("../../tests/fixtures/preferences-0.6.3.json");
        fs::write(&path, json).unwrap();
        let storage = PreferencesStorage::new(path);

        let loaded = storage.load().unwrap();

        assert_eq!(loaded.max_backups, 50);
        assert_eq!(loaded.excluded_apps, ["keepassxc"]);
        storage.save(&loaded).unwrap();
        assert_eq!(storage.load().unwrap(), loaded);
        // The format is unchanged, so there is no copy.
        assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 1);
    }
}
