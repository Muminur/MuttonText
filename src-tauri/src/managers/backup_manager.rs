//! Backup and restore functionality for combos, groups, and preferences.

use chrono::{DateTime, Duration, NaiveDateTime, Utc};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use thiserror::Error;

use crate::managers::combo_storage::{migrate_combo_library, CURRENT_SCHEMA_VERSION};
use crate::managers::storage::StorageError;
use crate::managers::versioned_file::{atomic_write, schema_version};
use crate::models::combo::Combo;
use crate::models::group::Group;
use crate::models::preferences::Preferences;

/// Errors that can occur during backup operations.
#[derive(Debug, Error)]
pub enum BackupError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Serialization error: {0}")]
    Serialization(String),
    #[error("Backup not found: {0}")]
    NotFound(String),
    #[error("Invalid backup file: {0}")]
    InvalidBackup(String),
    #[error("Invalid backup ID: {0}")]
    InvalidBackupId(String),
}

/// Information about a stored backup.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupInfo {
    pub id: String,
    pub timestamp: DateTime<Utc>,
    pub size_bytes: u64,
    pub combo_count: usize,
    pub path: PathBuf,
    /// `false` if the file cannot be read as a backup; it can only be deleted.
    pub valid: bool,
}

/// Metadata stored inside each backup file.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupMetadata {
    pub version: String,
    /// Format of the combos and groups, the same as in `combos.json`. Backups up
    /// to version 0.6.3 do not have it.
    #[serde(default = "first_schema_version")]
    pub schema_version: u32,
    pub created_at: DateTime<Utc>,
    pub app_version: String,
}

fn first_schema_version() -> u32 {
    1
}

/// Full backup data including metadata.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupData {
    pub metadata: BackupMetadata,
    pub combos: Vec<Combo>,
    pub groups: Vec<Group>,
    #[serde(default)]
    pub preferences: serde_json::Value,
}

impl BackupData {
    /// Returns the preferences, or `None` for a backup without any: up to
    /// version 0.6.3 the app stored an empty object.
    pub fn preferences(&self) -> Result<Option<Preferences>, BackupError> {
        match &self.preferences {
            serde_json::Value::Null => Ok(None),
            serde_json::Value::Object(fields) if fields.is_empty() => Ok(None),
            value => serde_json::from_value(value.clone())
                .map(Some)
                .map_err(|e| BackupError::InvalidBackup(e.to_string())),
        }
    }
}

const BACKUP_EXTENSION: &str = "btbackup";

/// Backup IDs are the UTC creation time; the file name is the ID.
const ID_FORMAT: &str = "%Y%m%d_%H%M%S_%3f";

/// A file in the backup directory, not opened yet.
struct BackupFile {
    id: String,
    path: PathBuf,
    size_bytes: u64,
    /// From the file name, or the modification time if it was renamed.
    timestamp: DateTime<Utc>,
}

/// Manages backup creation, restoration, and retention.
pub struct BackupManager {
    pub backup_dir: PathBuf,
    keeps_all_backups: bool,
}

impl BackupManager {
    pub fn new(backup_dir: PathBuf) -> Self {
        Self {
            backup_dir,
            keeps_all_backups: false,
        }
    }

    /// Stops removing old backups until the app is restarted. Used after user
    /// data was lost, when an old backup may be the only good copy.
    pub fn keep_all_backups(&mut self) {
        self.keeps_all_backups = true;
    }

    /// Backs up everything the user would miss, then removes the oldest backups
    /// beyond `preferences.max_backups`.
    ///
    /// The new backup, the one with the ID `keep` and the newest one with combos
    /// in it are never removed.
    pub fn back_up_and_prune(
        &self,
        combos: &[Combo],
        groups: &[Group],
        preferences: &Preferences,
        keep: Option<&str>,
    ) -> Result<BackupInfo, BackupError> {
        let prefs_json = serde_json::to_value(preferences)
            .map_err(|e| BackupError::Serialization(e.to_string()))?;
        let info = self.create_backup(combos, groups, &prefs_json)?;
        if self.keeps_all_backups {
            return Ok(info);
        }

        let kept = [info.id.as_str(), keep.unwrap_or_default()];
        if let Err(e) = self.prune(preferences.max_backups, &kept) {
            // The backup itself worked, which is what the caller needs to know.
            tracing::warn!("Failed to remove old backups: {}", e);
        }
        Ok(info)
    }

    /// Creates a backup if automatic backups are on and the last one is old
    /// enough. `now` is a parameter for tests.
    ///
    /// An empty library is not backed up: after a loss, such backups would
    /// gradually replace the ones that still have the data.
    pub fn auto_backup_if_due(
        &self,
        combos: &[Combo],
        groups: &[Group],
        preferences: &Preferences,
        now: DateTime<Utc>,
    ) -> Result<Option<BackupInfo>, BackupError> {
        if !preferences.backup_enabled || combos.is_empty() {
            return Ok(None);
        }
        if !is_auto_backup_due(preferences, self.last_backup_time(now)?, now) {
            return Ok(None);
        }
        self.back_up_and_prune(combos, groups, preferences, None)
            .map(Some)
    }

    /// Create a backup file containing combos, groups, and preferences.
    pub fn create_backup(
        &self,
        combos: &[Combo],
        groups: &[Group],
        preferences: &serde_json::Value,
    ) -> Result<BackupInfo, BackupError> {
        let mut now = Utc::now();
        let mut id = now.format(ID_FORMAT).to_string();
        while self.path_of(&id).exists() {
            now += Duration::milliseconds(1);
            id = now.format(ID_FORMAT).to_string();
        }
        let path = self.path_of(&id);

        let data = BackupData {
            metadata: BackupMetadata {
                version: "1.0".to_string(),
                schema_version: CURRENT_SCHEMA_VERSION,
                created_at: now,
                app_version: env!("CARGO_PKG_VERSION").to_string(),
            },
            combos: combos.to_vec(),
            groups: groups.to_vec(),
            preferences: preferences.clone(),
        };

        let json = serde_json::to_string_pretty(&data)
            .map_err(|e| BackupError::Serialization(e.to_string()))?;
        atomic_write(&path, json.as_bytes()).map_err(|e| match e {
            StorageError::Io(e) => BackupError::Io(e),
            other => BackupError::Io(std::io::Error::other(other)),
        })?;

        Ok(BackupInfo {
            id,
            timestamp: now,
            size_bytes: json.len() as u64,
            combo_count: combos.len(),
            path,
            valid: true,
        })
    }

    /// Reads a backup by its ID. This does not change the library.
    pub fn restore_backup(&self, backup_id: &str) -> Result<BackupData, BackupError> {
        read_backup(&self.existing_path(backup_id)?)
    }

    /// List all available backups, sorted by timestamp descending (newest first).
    ///
    /// Files that cannot be read as a backup are included with `valid: false`, so
    /// that the user can see and delete them.
    ///
    /// NOTE: This reads full backup files to extract metadata. This is acceptable
    /// for moderate numbers of backups but could be optimized by storing metadata
    /// separately if performance becomes an issue.
    pub fn list_backups(&self) -> Result<Vec<BackupInfo>, BackupError> {
        let mut backups: Vec<BackupInfo> = self
            .backup_files()?
            .into_iter()
            .map(|file| {
                let data = read_backup(&file.path)
                    .inspect_err(|e| tracing::warn!("Unreadable backup {:?}: {}", file.path, e))
                    .ok();
                BackupInfo {
                    id: file.id,
                    timestamp: data
                        .as_ref()
                        .map_or(file.timestamp, |d| d.metadata.created_at),
                    size_bytes: file.size_bytes,
                    combo_count: data.as_ref().map_or(0, |d| d.combos.len()),
                    path: file.path,
                    valid: data.is_some(),
                }
            })
            .collect();

        backups.sort_by_key(|b| std::cmp::Reverse(b.timestamp));
        Ok(backups)
    }

    /// Delete a backup by its ID.
    pub fn delete_backup(&self, backup_id: &str) -> Result<(), BackupError> {
        std::fs::remove_file(self.existing_path(backup_id)?)?;
        Ok(())
    }

    /// Removes the oldest backups beyond `max_backups`, except those in `keep` and
    /// the newest one with combos: backups of an emptied library must not push out
    /// the last one that has the data.
    ///
    /// Unreadable files are neither counted nor removed: they may be backups of
    /// a newer version, and the user can delete them in the backup dialog.
    fn prune(&self, max_backups: u32, keep: &[&str]) -> Result<(), BackupError> {
        let mut backups = self.list_backups()?;
        backups.retain(|b| b.valid);
        let excess = backups.len().saturating_sub(max_backups as usize);
        let with_combos = backups.iter().find(|b| b.combo_count > 0);
        let with_combos = with_combos.map(|b| b.id.as_str());
        for backup in backups
            .iter()
            .rev()
            .filter(|b| !keep.contains(&b.id.as_str()) && Some(b.id.as_str()) != with_combos)
            .take(excess)
        {
            std::fs::remove_file(&backup.path)?;
        }
        Ok(())
    }

    /// Returns when the newest usable backup was made.
    ///
    /// Backups dated after `now` were made while the clock was wrong and are
    /// ignored; otherwise they would stop automatic backups until that date.
    fn last_backup_time(&self, now: DateTime<Utc>) -> Result<Option<DateTime<Utc>>, BackupError> {
        let mut files = self.backup_files()?;
        files.sort_by_key(|f| std::cmp::Reverse(f.timestamp));
        // Lazy: normally only the newest file is opened.
        Ok(files
            .iter()
            .filter(|f| f.timestamp <= now)
            .filter_map(|f| read_backup(&f.path).ok())
            .map(|data| data.metadata.created_at)
            .find(|created_at| *created_at <= now))
    }

    /// Lists the backup files without opening them.
    fn backup_files(&self) -> Result<Vec<BackupFile>, BackupError> {
        if !self.backup_dir.exists() {
            return Ok(Vec::new());
        }

        let mut files = Vec::new();
        for path in std::fs::read_dir(&self.backup_dir)?
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.extension().is_some_and(|e| e == BACKUP_EXTENSION))
        {
            let Some(id) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            let Ok(metadata) = std::fs::metadata(&path) else {
                continue;
            };
            if !metadata.is_file() {
                continue;
            }
            let timestamp = NaiveDateTime::parse_from_str(id, ID_FORMAT)
                .map(|t| t.and_utc())
                .or_else(|_| metadata.modified().map(DateTime::from))
                .unwrap_or_default();
            files.push(BackupFile {
                id: id.to_string(),
                size_bytes: metadata.len(),
                timestamp,
                path,
            });
        }
        Ok(files)
    }

    fn path_of(&self, id: &str) -> PathBuf {
        self.backup_dir.join(format!("{id}.{BACKUP_EXTENSION}"))
    }

    /// Returns the path of an existing backup.
    ///
    /// IDs come from the webview. They are only compared with the names of the
    /// files in the backup directory and never become a part of a path, so they
    /// cannot lead out of it.
    fn existing_path(&self, backup_id: &str) -> Result<PathBuf, BackupError> {
        let mut files = self.backup_files()?.into_iter();
        if let Some(file) = files.find(|file| file.id == backup_id) {
            return Ok(file.path);
        }
        let is_plain_name = !backup_id.is_empty()
            && backup_id
                .chars()
                .all(|c| c.is_alphanumeric() || c == '_' || c == '-');
        Err(if is_plain_name {
            BackupError::NotFound(backup_id.to_string())
        } else {
            BackupError::InvalidBackupId(backup_id.to_string())
        })
    }
}

fn read_backup(path: &Path) -> Result<BackupData, BackupError> {
    let invalid = |message: String| BackupError::InvalidBackup(message);
    let json: serde_json::Value =
        serde_json::from_slice(&std::fs::read(path)?).map_err(|e| invalid(e.to_string()))?;
    let version = schema_version(&json["metadata"]);
    let json = migrate_combo_library(json, version, CURRENT_SCHEMA_VERSION)
        .map_err(|e| invalid(e.to_string()))?;
    serde_json::from_value(json).map_err(|e| invalid(e.to_string()))
}

/// Decides whether an automatic backup should be made at `now`.
pub fn is_auto_backup_due(
    preferences: &Preferences,
    last_backup: Option<DateTime<Utc>>,
    now: DateTime<Utc>,
) -> bool {
    // The preferences file is not validated on load; 0 would mean "always".
    let interval = Duration::hours(preferences.backup_interval_hours.max(1).into());
    preferences.backup_enabled && last_backup.is_none_or(|last| now - last >= interval)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    fn make_manager(dir: &TempDir) -> BackupManager {
        BackupManager::new(dir.path().to_path_buf())
    }

    fn sample_combos() -> Vec<Combo> {
        use crate::models::combo::ComboBuilder;
        vec![ComboBuilder::new()
            .keyword("sig")
            .snippet("hello")
            .build()
            .unwrap()]
    }

    fn sample_groups() -> Vec<Group> {
        vec![Group::new("Test")]
    }

    // ── Create & Restore Roundtrip ───────────────────────────────

    #[test]
    fn test_create_and_restore_backup() {
        let dir = TempDir::new().unwrap();
        let mgr = make_manager(&dir);
        let prefs = serde_json::json!({"theme": "dark"});

        let info = mgr
            .create_backup(&sample_combos(), &sample_groups(), &prefs)
            .unwrap();
        assert_eq!(info.combo_count, 1);
        assert!(info.path.exists());

        let data = mgr.restore_backup(&info.id).unwrap();
        assert_eq!(data.combos.len(), 1);
        assert_eq!(data.combos[0].keyword, "sig");
        assert_eq!(data.groups[0].name, "Test");
        assert_eq!(data.preferences["theme"], "dark");
        assert_eq!(data.metadata.version, "1.0");
    }

    // ── List Backups ─────────────────────────────────────────────

    #[test]
    fn test_list_backups_empty() {
        let dir = TempDir::new().unwrap();
        let mgr = make_manager(&dir);
        let list = mgr.list_backups().unwrap();
        assert!(list.is_empty());
    }

    #[test]
    fn test_list_backups_sorted() {
        let dir = TempDir::new().unwrap();
        let mgr = make_manager(&dir);
        let prefs = serde_json::json!({});

        let info1 = mgr.create_backup(&sample_combos(), &[], &prefs).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(10));
        let info2 = mgr.create_backup(&sample_combos(), &[], &prefs).unwrap();

        let list = mgr.list_backups().unwrap();
        assert_eq!(list.len(), 2);
        // Newest first
        assert_eq!(list[0].id, info2.id);
        assert_eq!(list[1].id, info1.id);
    }

    // ── Delete Backup ────────────────────────────────────────────

    #[test]
    fn test_delete_backup() {
        let dir = TempDir::new().unwrap();
        let mgr = make_manager(&dir);
        let prefs = serde_json::json!({});

        let info = mgr.create_backup(&sample_combos(), &[], &prefs).unwrap();
        assert!(info.path.exists());

        mgr.delete_backup(&info.id).unwrap();
        assert!(!info.path.exists());
    }

    #[test]
    fn test_delete_backup_not_found() {
        let dir = TempDir::new().unwrap();
        let mgr = make_manager(&dir);
        let result = mgr.delete_backup("nonexistent");
        assert!(result.is_err());
    }

    // ── Retention ────────────────────────────────────────────────

    fn prefs_keeping(max_backups: u32) -> Preferences {
        Preferences {
            max_backups,
            ..Default::default()
        }
    }

    fn ids(mgr: &BackupManager) -> Vec<String> {
        mgr.list_backups()
            .unwrap()
            .into_iter()
            .map(|b| b.id)
            .collect()
    }

    fn back_up(mgr: &BackupManager, prefs: &Preferences) -> BackupInfo {
        mgr.back_up_and_prune(&sample_combos(), &sample_groups(), prefs, None)
            .unwrap()
    }

    #[test]
    fn test_back_up_and_prune_includes_preferences() {
        let dir = TempDir::new().unwrap();
        let mgr = make_manager(&dir);
        let prefs = Preferences {
            excluded_apps: vec!["keepassxc".into()],
            ..Default::default()
        };

        let info = back_up(&mgr, &prefs);

        let data = mgr.restore_backup(&info.id).unwrap();
        assert_eq!(data.preferences().unwrap().unwrap(), prefs);
    }

    #[test]
    fn test_back_up_and_prune_keeps_the_newest() {
        let dir = TempDir::new().unwrap();
        let mgr = make_manager(&dir);
        let created: Vec<String> = (0..4)
            .map(|_| back_up(&mgr, &prefs_keeping(2)).id)
            .collect();

        assert_eq!(ids(&mgr), vec![created[3].clone(), created[2].clone()]);
    }

    #[test]
    fn test_back_up_and_prune_never_removes_the_kept_or_the_new_backup() {
        let dir = TempDir::new().unwrap();
        let mgr = make_manager(&dir);
        let oldest = back_up(&mgr, &prefs_keeping(3)).id;
        back_up(&mgr, &prefs_keeping(3));

        let new = mgr
            .back_up_and_prune(&sample_combos(), &[], &prefs_keeping(1), Some(&oldest))
            .unwrap();

        assert_eq!(ids(&mgr), vec![new.id, oldest]);
    }

    #[test]
    fn test_back_up_and_prune_with_zero_limit_keeps_the_new_backup() {
        // The preferences file is not validated when it is loaded.
        let dir = TempDir::new().unwrap();
        let mgr = make_manager(&dir);
        let new = back_up(&mgr, &prefs_keeping(0)).id;
        assert_eq!(ids(&mgr), vec![new]);
    }

    #[test]
    fn test_backups_of_an_empty_library_do_not_remove_the_last_one_with_combos() {
        let dir = TempDir::new().unwrap();
        let mgr = make_manager(&dir);
        let good = back_up(&mgr, &prefs_keeping(2)).id;
        let empty: Vec<_> = (0..3)
            .map(|_| mgr.back_up_and_prune(&[], &[], &prefs_keeping(2), None))
            .map(|info| info.unwrap().id)
            .collect();
        assert_eq!(ids(&mgr), [&empty[2], &good].map(String::clone));
    }

    #[test]
    fn test_no_backup_is_removed_after_a_recovery() {
        let dir = TempDir::new().unwrap();
        let mut mgr = make_manager(&dir);
        let old: Vec<_> = (0..3).map(|_| back_up(&mgr, &prefs_keeping(10))).collect();
        mgr.keep_all_backups();
        let new = back_up(&mgr, &prefs_keeping(1));
        assert_eq!(
            ids(&mgr),
            [&new.id, &old[2].id, &old[1].id, &old[0].id].map(String::clone)
        );
    }

    // ── Format version ───────────────────────────────────────────

    #[test]
    fn test_backup_of_version_0_6_3_gets_the_combo_flags_back() {
        // Backups had no format version then, see `migrate_combo_library`.
        let dir = TempDir::new().unwrap();
        let mgr = make_manager(&dir);
        let mut json: serde_json::Value =
            serde_json::from_str(include_str!("../../tests/fixtures/combos-0.6.3.json")).unwrap();
        json.as_object_mut().unwrap().remove("schemaVersion");
        json["metadata"] = serde_json::json!({
            "version": "1.0", "createdAt": "2026-02-01T10:00:00Z", "appVersion": "0.6.3",
        });
        std::fs::write(mgr.path_of("old"), json.to_string()).unwrap();

        let data = mgr.restore_backup("old").unwrap();

        let enabled: Vec<bool> = data.combos.iter().map(|c| c.enabled).collect();
        assert_eq!(enabled, [true, false, true, true]);
        assert!(!data.groups[1].enabled);
        assert_eq!(mgr.list_backups().unwrap()[0].combo_count, 4);
    }

    #[test]
    fn test_new_backup_keeps_the_flags_of_combos_in_disabled_groups() {
        let dir = TempDir::new().unwrap();
        let mgr = make_manager(&dir);
        let mut groups = sample_groups();
        groups[0].enabled = false;
        let mut combos = sample_combos();
        combos[0].group_id = groups[0].id;
        combos[0].enabled = false;

        let info = mgr
            .create_backup(&combos, &groups, &serde_json::json!({}))
            .unwrap();

        let data = mgr.restore_backup(&info.id).unwrap();
        assert_eq!((data.combos, data.groups), (combos, groups));
        let json: serde_json::Value =
            serde_json::from_slice(&std::fs::read(info.path).unwrap()).unwrap();
        assert_eq!(json["metadata"]["schemaVersion"], 2);
    }

    #[test]
    fn test_back_up_and_prune_leaves_unreadable_files_alone() {
        let dir = TempDir::new().unwrap();
        let mgr = make_manager(&dir);
        let corrupt = dir.path().join("20200101_000000_000.btbackup");
        std::fs::write(&corrupt, "{ truncated").unwrap();
        for _ in 0..3 {
            back_up(&mgr, &prefs_keeping(2));
        }

        assert!(corrupt.exists());
        let valid = mgr.list_backups().unwrap().into_iter().filter(|b| b.valid);
        assert_eq!(valid.count(), 2);
    }

    #[test]
    fn test_backups_created_in_the_same_millisecond_are_all_kept() {
        let dir = TempDir::new().unwrap();
        let mgr = make_manager(&dir);
        for _ in 0..5 {
            back_up(&mgr, &prefs_keeping(10));
        }
        assert_eq!(ids(&mgr).len(), 5);
        // Written through a temporary file, which must not be left behind.
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 5);
    }

    // ── Unreadable files ─────────────────────────────────────────

    #[test]
    fn test_list_backups_flags_unreadable_files() {
        let dir = TempDir::new().unwrap();
        let mgr = make_manager(&dir);
        let good = back_up(&mgr, &Preferences::default()).id;
        std::fs::write(dir.path().join("20200101_120000_500.btbackup"), "{ cut").unwrap();
        std::fs::write(dir.path().join("renamed.btbackup"), [0xff, 0xfe]).unwrap();
        std::fs::write(dir.path().join("notes.txt"), "not a backup").unwrap();
        std::fs::create_dir(dir.path().join("folder.btbackup")).unwrap();

        let list = mgr.list_backups().unwrap();

        assert_eq!(list.len(), 3);
        let find = |id: &str| list.iter().find(|b| b.id == id).unwrap();
        assert!(find(&good).valid);
        assert!(!find("renamed").valid);
        let cut = find("20200101_120000_500");
        assert!(!cut.valid);
        assert_eq!(cut.combo_count, 0);
        assert_eq!(cut.timestamp.to_rfc3339(), "2020-01-01T12:00:00.500+00:00");

        assert!(matches!(
            mgr.restore_backup("renamed"),
            Err(BackupError::InvalidBackup(_))
        ));
        mgr.delete_backup("renamed").unwrap();
        assert_eq!(mgr.list_backups().unwrap().len(), 2);
    }

    #[test]
    fn test_every_listed_backup_can_be_restored_and_deleted() {
        // Names that file managers and browsers give to copies.
        let dir = TempDir::new().unwrap();
        let mgr = make_manager(&dir);
        let original = back_up(&mgr, &Preferences::default()).path;
        for name in ["20260101_120000_000 (1)", "before.the.move", "Kopie – März"] {
            let copy = dir.path().join(format!("{name}.btbackup"));
            std::fs::copy(&original, copy).unwrap();
        }

        let list = mgr.list_backups().unwrap();
        assert_eq!(list.len(), 4);
        for backup in list {
            let restored = mgr.restore_backup(&backup.id).map(|data| data.combos.len());
            assert!(matches!(restored, Ok(1)), "{}: {restored:?}", backup.id);
            mgr.delete_backup(&backup.id).unwrap();
        }
        assert!(mgr.list_backups().unwrap().is_empty());
    }

    // ── Preferences in backups ───────────────────────────────────

    fn backup_with_preferences(preferences: serde_json::Value) -> BackupData {
        BackupData {
            metadata: BackupMetadata {
                version: "1.0".to_string(),
                schema_version: 1,
                created_at: Utc::now(),
                app_version: "0.6.3".to_string(),
            },
            combos: vec![],
            groups: vec![],
            preferences,
        }
    }

    #[test]
    fn test_backup_without_preferences() {
        // Backups up to 0.6.3 contain an empty object here.
        let data = backup_with_preferences(serde_json::json!({}));
        assert!(data.preferences().unwrap().is_none());
        let data = backup_with_preferences(serde_json::Value::Null);
        assert!(data.preferences().unwrap().is_none());

        let mut json = serde_json::to_value(&data).unwrap();
        json.as_object_mut().unwrap().remove("preferences");
        let data: BackupData = serde_json::from_value(json).unwrap();
        assert!(data.preferences().unwrap().is_none());
    }

    #[test]
    fn test_backup_with_unusable_preferences() {
        let data = backup_with_preferences(serde_json::json!({ "theme": "plaid" }));
        assert!(matches!(
            data.preferences(),
            Err(BackupError::InvalidBackup(_))
        ));
    }

    // ── Automatic backups ────────────────────────────────────────

    fn auto_prefs(backup_enabled: bool, backup_interval_hours: u32) -> Preferences {
        Preferences {
            backup_enabled,
            backup_interval_hours,
            ..Default::default()
        }
    }

    #[test]
    fn test_is_auto_backup_due() {
        let now = Utc::now();
        let ago = |hours| Some(now - chrono::Duration::hours(hours));
        let due =
            |enabled, interval, last| is_auto_backup_due(&auto_prefs(enabled, interval), last, now);

        assert!(due(true, 24, None));
        assert!(due(true, 24, ago(24)));
        assert!(due(true, 24, ago(100)));
        assert!(!due(true, 24, ago(23)));
        assert!(!due(true, 24, Some(now)));
        assert!(!due(false, 24, None));
        assert!(!due(false, 24, ago(100)));
        // An interval of 0 can only come from a hand-edited file.
        assert!(!due(true, 0, Some(now)));
        assert!(due(true, 0, ago(1)));
    }

    #[test]
    fn test_auto_backup_if_due_follows_the_interval() {
        let dir = TempDir::new().unwrap();
        let mgr = make_manager(&dir);
        let (combos, groups) = (sample_combos(), sample_groups());
        let prefs = auto_prefs(true, 24);
        let run = |now| {
            mgr.auto_backup_if_due(&combos, &groups, &prefs, now)
                .unwrap()
        };

        let first = run(Utc::now()).expect("no backup exists yet");
        assert!(run(Utc::now()).is_none());
        assert!(run(first.timestamp + chrono::Duration::hours(23)).is_none());
        assert!(run(first.timestamp + chrono::Duration::hours(24)).is_some());
    }

    #[test]
    fn test_auto_backup_if_due_respects_the_switch_and_skips_an_empty_library() {
        let dir = TempDir::new().unwrap();
        let mgr = make_manager(&dir);
        let off = auto_prefs(false, 24);
        let on = auto_prefs(true, 24);
        let combos = sample_combos();

        assert!(mgr
            .auto_backup_if_due(&combos, &[], &off, Utc::now())
            .unwrap()
            .is_none());
        // Daily backups of an emptied library would push out the good ones.
        assert!(mgr
            .auto_backup_if_due(&[], &sample_groups(), &on, Utc::now())
            .unwrap()
            .is_none());
        assert!(mgr.list_backups().unwrap().is_empty());
    }

    #[test]
    fn test_auto_backup_if_due_ignores_unreadable_and_future_backups() {
        let dir = TempDir::new().unwrap();
        let mgr = make_manager(&dir);
        let prefs = auto_prefs(true, 24);
        let now = Utc::now();
        let recent = (now - chrono::Duration::hours(1)).format("%Y%m%d_%H%M%S_%3f");
        std::fs::write(dir.path().join(format!("{recent}.btbackup")), "{ cut").unwrap();
        let combos = sample_combos();
        let run = |at| mgr.auto_backup_if_due(&combos, &[], &prefs, at).unwrap();

        assert!(run(now).is_some());
        // The clock was wrong until now: the backup above lies in the future.
        assert!(run(now - chrono::Duration::days(365)).is_some());
    }

    // ── Restore Not Found ────────────────────────────────────────

    #[test]
    fn test_restore_nonexistent() {
        let dir = TempDir::new().unwrap();
        let mgr = make_manager(&dir);
        let result = mgr.restore_backup("nonexistent");
        assert!(result.is_err());
    }

    // ── Error Display ────────────────────────────────────────────

    #[test]
    fn test_backup_error_display() {
        let err = BackupError::NotFound("test".to_string());
        assert_eq!(err.to_string(), "Backup not found: test");
    }

    // ── Backup ID Validation ─────────────────────────────────────

    #[test]
    fn test_restore_backup_invalid_id_with_path_traversal() {
        let dir = TempDir::new().unwrap();
        let mgr = make_manager(&dir);
        let result = mgr.restore_backup("../etc/passwd");
        assert!(result.is_err());
        match result.unwrap_err() {
            BackupError::InvalidBackupId(_) => {}
            _ => panic!("Expected InvalidBackupId error"),
        }
    }

    #[test]
    fn test_restore_backup_invalid_id_with_special_chars() {
        let dir = TempDir::new().unwrap();
        let mgr = make_manager(&dir);
        let result = mgr.restore_backup("backup;rm -rf /");
        assert!(result.is_err());
        match result.unwrap_err() {
            BackupError::InvalidBackupId(_) => {}
            _ => panic!("Expected InvalidBackupId error"),
        }
    }

    #[test]
    fn test_restore_backup_valid_id_with_underscores_hyphens() {
        let dir = TempDir::new().unwrap();
        let mgr = make_manager(&dir);
        // Valid IDs with underscores and hyphens should pass validation
        // (but will fail with NotFound since the file doesn't exist)
        let result = mgr.restore_backup("20240101_120000_000");
        assert!(result.is_err());
        match result.unwrap_err() {
            BackupError::NotFound(_) => {}
            _ => panic!("Expected NotFound error, not InvalidBackupId"),
        }
    }

    #[test]
    fn test_delete_backup_invalid_id_with_path_traversal() {
        let dir = TempDir::new().unwrap();
        let mgr = make_manager(&dir);
        let result = mgr.delete_backup("../etc/passwd");
        assert!(result.is_err());
        match result.unwrap_err() {
            BackupError::InvalidBackupId(_) => {}
            _ => panic!("Expected InvalidBackupId error"),
        }
    }

    #[test]
    fn test_delete_backup_valid_id_format() {
        let dir = TempDir::new().unwrap();
        let mgr = make_manager(&dir);
        // Valid ID format should pass validation (but NotFound since file doesn't exist)
        let result = mgr.delete_backup("backup-2024_01_01");
        assert!(result.is_err());
        match result.unwrap_err() {
            BackupError::NotFound(_) => {}
            _ => panic!("Expected NotFound error, not InvalidBackupId"),
        }
    }

    #[test]
    fn test_backup_ids_cannot_leave_the_backup_directory() {
        let dir = TempDir::new().unwrap();
        let backups = dir.path().join("backups");
        let mgr = BackupManager::new(backups.clone());
        back_up(&mgr, &Preferences::default());
        // A valid backup outside the directory that must stay out of reach.
        let inside = mgr.list_backups().unwrap().remove(0).path;
        let outside = dir.path().join("outside.btbackup");
        std::fs::copy(inside, &outside).unwrap();
        let absolute = dir.path().join("outside");

        for id in [
            "../outside",
            "..\\outside",
            "./../outside",
            "x/../../outside",
            "..",
            ".",
            "",
            "C:outside",
            "outside\0",
            "%2e%2e%2foutside",
            absolute.to_str().unwrap(),
        ] {
            for result in [mgr.restore_backup(id).map(|_| ()), mgr.delete_backup(id)] {
                assert!(
                    matches!(result, Err(BackupError::InvalidBackupId(_))),
                    "{id:?}: {result:?}"
                );
            }
        }
        assert!(outside.exists());
    }

    // ── Serialization ────────────────────────────────────────────

    #[test]
    fn test_backup_info_serialization() {
        let info = BackupInfo {
            id: "20240101_120000_000".to_string(),
            timestamp: Utc::now(),
            size_bytes: 1024,
            combo_count: 5,
            path: PathBuf::from("/tmp/test.btbackup"),
            valid: true,
        };
        let json = serde_json::to_string(&info).unwrap();
        assert!(json.contains("sizeBytes"));
        assert!(json.contains("comboCount"));
        assert!(json.contains("\"valid\":true"));
    }
}
