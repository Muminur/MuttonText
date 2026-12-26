//! Persistence for the combo library (groups and combos).
//!
//! `VersionedFile` does the reading and writing of `combos.json`; this module
//! knows its contents and how they changed between format versions.

use std::path::PathBuf;

use serde_json::Value;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::models::combo::Combo;
use crate::models::group::Group;
use crate::models::library::ComboLibrary;

use super::storage::StorageError;
use super::versioned_file::{self, VersionedFile};

/// Lightweight combo summary without snippet text (MT-1108).
///
/// Used for listing combos in the UI without loading full snippet content,
/// which can be large for rich snippets.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ComboSummary {
    pub id: Uuid,
    pub keyword: String,
    pub name: String,
    pub group_id: Uuid,
}

/// Format version of `combos.json`. Backups use the same format for their combos
/// and groups.
///
/// Version 2: disabling a group no longer changes the `enabled` flags of its
/// combos.
pub(crate) const CURRENT_SCHEMA_VERSION: u32 = 2;

/// Manages loading and saving the combo library to disk.
pub struct ComboStorage {
    file: VersionedFile,
}

impl ComboStorage {
    /// Creates a new `ComboStorage` that reads from and writes to `path`.
    pub fn new(path: PathBuf) -> Self {
        Self {
            file: VersionedFile::new(path, CURRENT_SCHEMA_VERSION, migrate_combo_library_step),
        }
    }

    /// Loads the combo library from disk, upgrading older formats.
    ///
    /// If the file does not exist, returns a default `ComboLibrary`.
    pub fn load(&self) -> Result<ComboLibrary, StorageError> {
        Ok(self.load_existing()?.unwrap_or_else(|| {
            tracing::info!("Combo library file not found, returning default");
            ComboLibrary::new("1.0")
        }))
    }

    /// Like `load`, but returns `None` if the file does not exist.
    pub fn load_existing(&self) -> Result<Option<ComboLibrary>, StorageError> {
        self.file.load_with(parse_library)
    }

    /// Like `load_existing`, for a file that is already in use. This does not change
    /// whether it can be replaced if it cannot be opened, neither now nor before.
    pub fn reload(&self) -> Result<Option<ComboLibrary>, StorageError> {
        self.file.reload_with(parse_library)
    }

    /// The combos and groups of the loaded file that could not be read, each with
    /// the reason. The library does not have them.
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

    /// Loads only combo summaries (id, keyword, name, group_id) without snippets.
    ///
    /// This is faster than `load()` for UI list views that don't need snippet text.
    /// Falls back to a full load internally but only returns summary fields.
    pub fn get_combo_summaries(&self) -> Result<Vec<ComboSummary>, StorageError> {
        let library = self.load()?;
        let summaries = library
            .combos
            .iter()
            .map(|c| ComboSummary {
                id: c.id,
                keyword: c.keyword.clone(),
                name: c.name.clone(),
                group_id: c.group_id,
            })
            .collect();
        Ok(summaries)
    }

    /// Saves the combo library to disk atomically.
    pub fn save(&self, library: &ComboLibrary) -> Result<(), StorageError> {
        self.file.save(library)
    }
}

/// Reads a library. Combos and groups that cannot be read are left out, so that a
/// single one does not cost all the others.
fn parse_library(
    json: Value,
    left_out: &mut Vec<String>,
) -> Result<ComboLibrary, serde_json::Error> {
    let error = match ComboLibrary::deserialize(&json) {
        Ok(library) => return Ok(library),
        Err(e) => e,
    };
    let mut usable = json;
    leave_out_unreadable::<Group>(usable.get_mut("groups"), "Group", "name", left_out);
    let combos_before = left_out.len();
    leave_out_unreadable::<Combo>(usable.get_mut("combos"), "Combo", "keyword", left_out);

    let library: ComboLibrary = serde_json::from_value(usable)?;
    if library.combos.is_empty() && left_out.len() > combos_before {
        // Not a single combo is left. With an error, a backup is used instead.
        return Err(error);
    }
    Ok(library)
}

/// Removes the entries of `list` that are not a `T` and describes them. `label`
/// is the field that the user knows an entry by.
fn leave_out_unreadable<T: DeserializeOwned>(
    list: Option<&mut Value>,
    kind: &str,
    label: &str,
    left_out: &mut Vec<String>,
) {
    let Some(entries) = list.and_then(Value::as_array_mut) else {
        return;
    };
    let mut number = 0;
    entries.retain(|entry| {
        number += 1;
        let Err(e) = T::deserialize(entry) else {
            return true;
        };
        left_out.push(match entry[label].as_str() {
            Some(name) => format!("{kind} '{name}': {e}"),
            None => format!("{kind} {number}: {e}"),
        });
        false
    });
}

/// Upgrades the `groups` and `combos` of a library or a backup.
///
/// Each migration step is applied sequentially (from -> from+1 -> ... -> to).
pub fn migrate_combo_library(value: Value, from: u32, to: u32) -> Result<Value, StorageError> {
    versioned_file::migrate(value, from, to, migrate_combo_library_step)
}

/// Performs a single migration step from `version` to `version + 1`.
fn migrate_combo_library_step(value: Value, version: u32) -> Result<Value, StorageError> {
    match version {
        1 => Ok(migrate_v1_to_v2(value)),
        _ => Err(StorageError::MigrationFailed(format!(
            "No migration path from version {version} to {}",
            version + 1
        ))),
    }
}

/// In version 1, disabling a group also disabled its combos, and enabling it
/// enabled all of them again. Version 2 leaves the combos alone, so combos of a
/// disabled group would stay off for good after the group is enabled. Their
/// flags are therefore set now; the disabled group still keeps them from
/// expanding.
fn migrate_v1_to_v2(mut value: Value) -> Value {
    let entries = |key: &str| value[key].as_array().cloned().unwrap_or_default();
    let disabled_groups: Vec<Value> = entries("groups")
        .into_iter()
        .filter(|group| group["enabled"] == false)
        .map(|group| group["id"].clone())
        .collect();
    let combos = value.get_mut("combos").and_then(Value::as_array_mut);
    for combo in combos.into_iter().flatten() {
        if combo.is_object() && disabled_groups.contains(&combo["groupId"]) {
            combo["enabled"] = true.into();
        }
    }
    value
}

#[cfg(test)]
mod tests {
    use super::versioned_file::SCHEMA_VERSION_KEY;
    use super::*;
    use crate::models::combo::ComboBuilder;
    use crate::models::group::Group;
    use std::fs;

    fn make_test_library() -> ComboLibrary {
        let mut lib = ComboLibrary::new("1.0");
        let group = Group::new("Test Group");
        let combo = ComboBuilder::new()
            .keyword("sig")
            .snippet("Best regards")
            .group_id(group.id)
            .build()
            .unwrap();
        lib.add_group(group);
        lib.add_combo(combo);
        lib
    }

    #[test]
    fn test_save_and_load_roundtrip() {
        let tmp = tempfile::tempdir().expect("create temp dir");
        let path = tmp.path().join("combos.json");
        let storage = ComboStorage::new(path);

        let library = make_test_library();
        storage.save(&library).expect("save");
        let loaded = storage.load().expect("load");

        assert_eq!(loaded.groups.len(), library.groups.len());
        assert_eq!(loaded.combos.len(), library.combos.len());
        assert_eq!(loaded.combos[0].keyword, "sig");
    }

    #[test]
    fn test_load_nonexistent_returns_default() {
        let tmp = tempfile::tempdir().expect("create temp dir");
        let path = tmp.path().join("does_not_exist.json");
        let storage = ComboStorage::new(path);

        let loaded = storage.load().expect("load default");
        assert!(loaded.combos.is_empty());
    }

    #[test]
    fn test_save_creates_parent_directories() {
        let tmp = tempfile::tempdir().expect("create temp dir");
        let path = tmp.path().join("nested").join("dir").join("combos.json");
        let storage = ComboStorage::new(path.clone());

        let library = ComboLibrary::new("1.0");
        storage.save(&library).expect("save");
        assert!(path.exists());
    }

    #[test]
    fn test_atomic_write_no_tmp_file_remains() {
        let tmp = tempfile::tempdir().expect("create temp dir");
        let path = tmp.path().join("combos.json");
        let storage = ComboStorage::new(path.clone());

        let library = ComboLibrary::new("1.0");
        storage.save(&library).expect("save");

        let tmp_path = path.with_extension("tmp");
        assert!(
            !tmp_path.exists(),
            "temp file should be removed after atomic write"
        );
    }

    #[test]
    fn test_saved_json_contains_schema_version() {
        let tmp = tempfile::tempdir().expect("create temp dir");
        let path = tmp.path().join("combos.json");
        let storage = ComboStorage::new(path.clone());

        let library = ComboLibrary::new("1.0");
        storage.save(&library).expect("save");

        let content = fs::read_to_string(&path).expect("read file");
        let json: Value = serde_json::from_str(&content).expect("parse JSON");
        assert_eq!(
            json.get(SCHEMA_VERSION_KEY).and_then(|v| v.as_u64()),
            Some(CURRENT_SCHEMA_VERSION as u64)
        );
    }

    #[test]
    fn test_saved_json_is_pretty_printed() {
        let tmp = tempfile::tempdir().expect("create temp dir");
        let path = tmp.path().join("combos.json");
        let storage = ComboStorage::new(path.clone());

        let library = ComboLibrary::new("1.0");
        storage.save(&library).expect("save");

        let content = fs::read_to_string(&path).expect("read file");
        // Pretty-printed JSON has newlines and indentation.
        assert!(content.contains('\n'));
        assert!(content.contains("  "));
    }

    #[test]
    fn test_migrate_combo_library_no_op_when_versions_equal() {
        let value = serde_json::json!({"version": "1.0", "groups": [], "combos": []});
        let result = migrate_combo_library(value.clone(), 1, 1);
        assert!(result.is_ok());
        assert_eq!(result.unwrap(), value);
    }

    #[test]
    fn test_migrate_combo_library_fails_for_unknown_version() {
        let value = serde_json::json!({"version": "1.0"});
        let result = migrate_combo_library(value, 99, 100);
        assert!(result.is_err());
    }

    #[test]
    fn test_every_older_version_has_a_migration() {
        for from in 1..CURRENT_SCHEMA_VERSION {
            let value = serde_json::json!({ "version": "1.0", "groups": [], "combos": [] });
            let result = migrate_combo_library(value, from, CURRENT_SCHEMA_VERSION);
            assert!(result.is_ok(), "from version {from}: {result:?}");
        }
    }

    /// Up to 0.6.3, disabling a group also disabled its combos, and enabling it
    /// enabled all of them. Without the migration they would stay off for good.
    #[test]
    fn test_version_1_gives_combos_of_disabled_groups_their_flag_back() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("combos.json");
        fs::write(
            &path,
            include_str!("../../tests/fixtures/combos-0.6.3.json"),
        )
        .unwrap();

        let library = ComboStorage::new(path).load().unwrap();

        let enabled: Vec<(&str, bool)> = library
            .combos
            .iter()
            .map(|c| (c.keyword.as_str(), c.enabled))
            .collect();
        assert_eq!(
            enabled,
            [
                ("sig", true),
                (";addr", false),
                ("mtg", true),
                ("agenda", true)
            ]
        );
        let groups: Vec<(&str, bool)> = library
            .groups
            .iter()
            .map(|g| (g.name.as_str(), g.enabled))
            .collect();
        assert_eq!(groups, [("Default", true), ("Work", false)]);
    }

    #[test]
    fn test_version_2_keeps_the_flags_of_combos_in_disabled_groups() {
        let tmp = tempfile::tempdir().unwrap();
        let storage = ComboStorage::new(tmp.path().join("combos.json"));
        let mut library = make_test_library();
        library.groups[0].enabled = false;
        library.combos[0].enabled = false;
        storage.save(&library).unwrap();
        assert_eq!(storage.load().unwrap(), library);
    }

    // ── MT-1108: ComboSummary tests ──────────────────────────────

    #[test]
    fn test_get_combo_summaries() {
        let tmp = tempfile::tempdir().expect("create temp dir");
        let path = tmp.path().join("combos.json");
        let storage = ComboStorage::new(path);

        let library = make_test_library();
        storage.save(&library).expect("save");

        let summaries = storage.get_combo_summaries().expect("summaries");
        assert_eq!(summaries.len(), 1);
        assert_eq!(summaries[0].keyword, "sig");
        assert_eq!(summaries[0].name, "");
    }

    #[test]
    fn test_get_combo_summaries_empty() {
        let tmp = tempfile::tempdir().expect("create temp dir");
        let path = tmp.path().join("combos.json");
        let storage = ComboStorage::new(path);

        let summaries = storage.get_combo_summaries().expect("summaries");
        assert!(summaries.is_empty());
    }

    #[test]
    fn test_combo_summary_serialization() {
        let summary = ComboSummary {
            id: uuid::Uuid::new_v4(),
            keyword: "sig".to_string(),
            name: "Signature".to_string(),
            group_id: uuid::Uuid::new_v4(),
        };
        let json = serde_json::to_string(&summary).unwrap();
        assert!(json.contains("keyword"));
        assert!(json.contains("groupId"));
    }

    #[test]
    fn test_multiple_saves_overwrite() {
        let tmp = tempfile::tempdir().expect("create temp dir");
        let path = tmp.path().join("combos.json");
        let storage = ComboStorage::new(path);

        let lib1 = ComboLibrary::new("1.0");
        storage.save(&lib1).expect("save 1");

        let mut lib2 = ComboLibrary::new("1.0");
        let group = Group::new("G");
        lib2.add_group(group);
        storage.save(&lib2).expect("save 2");

        let loaded = storage.load().expect("load");
        assert_eq!(loaded.groups.len(), 1);
    }
}
