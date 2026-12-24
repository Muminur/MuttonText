//! Reading and writing the JSON files that hold the user's data.
//!
//! `ComboStorage` and `PreferencesStorage` both use `VersionedFile`, so the rules
//! that keep a file from being lost exist only once.

use std::cell::Cell;
use std::fs::{self, File};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

use chrono::Utc;
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::Value;

use super::storage::StorageError;

/// Key of the format version inside the JSON object.
pub(crate) const SCHEMA_VERSION_KEY: &str = "schemaVersion";

/// Upgrades JSON data from the given version to the next one.
pub(crate) type MigrationStep = fn(Value, u32) -> Result<Value, StorageError>;

/// What has to happen to the file on disk before it may be replaced.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Protection {
    None,
    /// It has another format version: keep a copy.
    KeepCopy(u32),
    /// It could not be read: move it aside.
    MoveAside,
}

/// A JSON file with a format version.
///
/// A file that `load` could not read, or that has another format version, is
/// never simply overwritten: the next `save` first moves it aside or copies it.
pub(crate) struct VersionedFile {
    path: PathBuf,
    version: u32,
    migrate_step: MigrationStep,
    protection: Cell<Protection>,
}

impl VersionedFile {
    pub fn new(path: PathBuf, version: u32, migrate_step: MigrationStep) -> Self {
        Self {
            path,
            version,
            migrate_step,
            protection: Cell::new(Protection::None),
        }
    }

    /// Reads the file, upgrading data of an older version. Returns `None` if
    /// there is no file. This does not write anything.
    pub fn load<T: DeserializeOwned>(&self) -> Result<Option<T>, StorageError> {
        let Some(content) = self.read()? else {
            self.protection.set(Protection::None);
            return Ok(None);
        };
        self.protection.set(Protection::MoveAside);

        let json: Value = serde_json::from_slice(&content)?;
        if !json.is_object() {
            let message = "the file does not contain a JSON object";
            return Err(<serde_json::Error as serde::de::Error>::custom(message).into());
        }
        let version = schema_version(&json);
        let json = migrate(json, version, self.version, self.migrate_step)?;
        let value = serde_json::from_value(json)?;

        self.protection.set(if version == self.version {
            Protection::None
        } else {
            Protection::KeepCopy(version)
        });
        Ok(Some(value))
    }

    /// Reads the raw content. This takes no lock: the file is only ever replaced
    /// as a whole, and a file system without locks must not make it look damaged.
    fn read(&self) -> Result<Option<Vec<u8>>, StorageError> {
        self.protection.set(Protection::MoveAside);
        match fs::read(&self.path) {
            Ok(content) => Ok(Some(content)),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    /// The format version of the loaded file if it is newer than this build.
    pub fn newer_version(&self) -> Option<u32> {
        match self.protection.get() {
            Protection::KeepCopy(version) if version > self.version => Some(version),
            _ => None,
        }
    }

    /// Writes the file atomically, with the format version of this build.
    pub fn save<T: Serialize>(&self, value: &T) -> Result<(), StorageError> {
        let mut json = serde_json::to_value(value)?;
        if let Some(object) = json.as_object_mut() {
            object.insert(SCHEMA_VERSION_KEY.to_string(), self.version.into());
        }
        let json = serde_json::to_string_pretty(&json)?;

        self.protect()?;
        atomic_write(&self.path, json.as_bytes())
    }

    /// Renames the file to a new, timestamped name next to it. Use this for a
    /// file that cannot be read, so that the user can still repair it.
    pub fn move_aside(&self) -> Result<PathBuf, StorageError> {
        let time = Utc::now().format("%Y%m%d-%H%M%S");
        let target = self.unused_sibling(|number| format!("corrupt-{time}{number}"));
        fs::rename(&self.path, &target)?;
        self.protection.set(Protection::None);
        Ok(target)
    }

    /// Does what has to happen before the file may be replaced.
    fn protect(&self) -> Result<(), StorageError> {
        let result = match self.protection.get() {
            Protection::None => return Ok(()),
            Protection::KeepCopy(version) => {
                let target = self.unused_sibling(|number| format!("v{version}{number}.bak"));
                tracing::info!("Copying {:?} to {:?}", self.path, target);
                fs::copy(&self.path, target).map(|_| ()).map_err(Into::into)
            }
            Protection::MoveAside => self.move_aside().map(|_| ()),
        };
        match result {
            // The user may have removed the file in the meantime.
            Err(StorageError::Io(e)) if e.kind() == ErrorKind::NotFound => {}
            result => result?,
        }
        self.protection.set(Protection::None);
        Ok(())
    }

    /// Returns a path next to the file that does not exist. `suffix` gets "" at
    /// first, then "-2", "-3" and so on.
    fn unused_sibling(&self, suffix: impl Fn(&str) -> String) -> PathBuf {
        let sibling = |number: &str| {
            let mut path = self.path.clone().into_os_string();
            path.push(".");
            path.push(suffix(number));
            PathBuf::from(path)
        };
        let mut path = sibling("");
        let mut number = 2;
        while path.exists() {
            path = sibling(&format!("-{number}"));
            number += 1;
        }
        path
    }
}

/// Reads the format version of JSON data. The first version had no such field.
pub(crate) fn schema_version(json: &Value) -> u32 {
    let version = json.get(SCHEMA_VERSION_KEY).and_then(Value::as_u64);
    version.map_or(1, |v| u32::try_from(v).unwrap_or(u32::MAX))
}

/// Applies every migration step from version `from` up to version `to`.
pub(crate) fn migrate(
    mut json: Value,
    from: u32,
    to: u32,
    step: MigrationStep,
) -> Result<Value, StorageError> {
    for version in from..to {
        json = step(json, version)?;
    }
    Ok(json)
}

/// Writes data to a file atomically.
///
/// 1. Writes to a `.tmp` file in the same directory.
/// 2. Fsyncs the temp file.
/// 3. Renames the temp file to the target path (atomic on the same filesystem).
/// 4. Acquires an exclusive lock on the temp file during write.
///
/// If the path is a symbolic link, the file it points to is replaced.
pub(crate) fn atomic_write(path: &Path, data: &[u8]) -> Result<(), StorageError> {
    let path = &fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let tmp_path = path.with_extension("tmp");

    // Ensure parent directory exists.
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }

    {
        let file = File::create(&tmp_path)?;
        fs2::FileExt::lock_exclusive(&file).map_err(|_| StorageError::FileLocked)?;

        let mut writer = std::io::BufWriter::new(&file);
        writer.write_all(data)?;
        writer.flush()?;
        file.sync_all()?;
        // Lock released on drop.
    }

    fs::rename(&tmp_path, path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    /// Version 2 renamed "old" to "new".
    fn step(mut json: Value, version: u32) -> Result<Value, StorageError> {
        assert_eq!(version, 1);
        let old = json.as_object_mut().unwrap().remove("old");
        json["new"] = old.unwrap_or_default();
        Ok(json)
    }

    fn file_with(content: impl AsRef<[u8]>) -> (TempDir, VersionedFile) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("data.json");
        fs::write(&path, content).unwrap();
        (dir, VersionedFile::new(path, 2, step))
    }

    /// The other files in the directory with their content.
    fn siblings(dir: &TempDir) -> Vec<(String, String)> {
        let mut files: Vec<_> = fs::read_dir(dir.path())
            .unwrap()
            .map(|entry| entry.unwrap())
            .filter(|entry| entry.file_name() != "data.json")
            .map(|entry| {
                (
                    entry.file_name().into_string().unwrap(),
                    String::from_utf8_lossy(&fs::read(entry.path()).unwrap()).into_owned(),
                )
            })
            .collect();
        files.sort();
        files
    }

    #[test]
    fn test_missing_file_loads_as_none() {
        let dir = tempfile::tempdir().unwrap();
        let file = VersionedFile::new(dir.path().join("data.json"), 2, step);
        assert_eq!(file.load::<Value>().unwrap(), None);
        file.save(&serde_json::json!({ "new": 1 })).unwrap();
        assert!(siblings(&dir).is_empty());
    }

    #[test]
    fn test_current_file_is_replaced_without_a_copy() {
        let (dir, file) = file_with(r#"{ "schemaVersion": 2, "new": 1 }"#);
        let mut json: Value = file.load().unwrap().unwrap();
        json["new"] = 2.into();
        file.save(&json).unwrap();
        assert_eq!(file.load::<Value>().unwrap().unwrap()["new"], 2);
        assert!(siblings(&dir).is_empty());
    }

    #[test]
    fn test_older_file_is_migrated_and_copied_before_the_first_save() {
        for original in [r#"{ "old": 1 }"#, r#"{ "schemaVersion": 1, "old": 1 }"#] {
            let (dir, file) = file_with(original);

            let json: Value = file.load().unwrap().unwrap();
            assert_eq!(json["new"], 1);
            assert_eq!(file.newer_version(), None);
            assert!(siblings(&dir).is_empty(), "reading must not write");

            file.save(&json).unwrap();
            file.save(&json).unwrap();
            let copy = ("data.json.v1.bak".to_string(), original.to_string());
            assert_eq!(siblings(&dir), [copy]);
        }
    }

    #[test]
    fn test_newer_file_is_reported_and_copied_before_the_first_save() {
        let original = r#"{ "schemaVersion": 7, "new": 1, "future": true }"#;
        let (dir, file) = file_with(original);

        let json: Value = file.load().unwrap().unwrap();
        assert_eq!(json["new"], 1);
        assert_eq!(file.newer_version(), Some(7));
        assert!(siblings(&dir).is_empty(), "reading must not write");

        file.save(&json).unwrap();
        file.save(&json).unwrap();
        let copy = ("data.json.v7.bak".to_string(), original.to_string());
        assert_eq!(siblings(&dir), [copy]);
    }

    #[test]
    fn test_an_earlier_copy_is_not_overwritten() {
        let original = r#"{ "schemaVersion": 7, "new": 2 }"#;
        let (dir, file) = file_with(original);
        fs::write(dir.path().join("data.json.v7.bak"), "earlier").unwrap();

        let json: Value = file.load().unwrap().unwrap();
        file.save(&json).unwrap();

        assert_eq!(
            siblings(&dir),
            [
                ("data.json.v7-2.bak".to_string(), original.to_string()),
                ("data.json.v7.bak".to_string(), "earlier".to_string()),
            ]
        );
    }

    #[test]
    fn test_unreadable_content_is_an_error() {
        let contents: [&[u8]; 5] = [b"", b"{ \"new\": ", b"[]", b"null", &[0xff, 0xfe, 0x00]];
        for content in contents {
            let (_dir, file) = file_with(content);
            let result = file.load::<Value>().map(|_| ());
            assert!(
                matches!(result, Err(StorageError::Serialization(_))),
                "{content:?}: {result:?}"
            );
        }
    }

    #[test]
    fn test_moved_aside_file_keeps_its_content_and_never_replaces_another() {
        let (dir, file) = file_with("{ first");
        assert!(file.load::<Value>().is_err());
        let first = file.move_aside().unwrap();
        fs::write(dir.path().join("data.json"), "{ second").unwrap();
        let second = file.move_aside().unwrap();

        assert_eq!(fs::read_to_string(&first).unwrap(), "{ first");
        assert_eq!(fs::read_to_string(&second).unwrap(), "{ second");
        assert_eq!(siblings(&dir).len(), 2);
        for path in [first, second] {
            assert_eq!(path.parent(), Some(dir.path()));
            let name = path.file_name().unwrap().to_str().unwrap();
            assert!(name.starts_with("data.json.corrupt-2"), "{name}");
        }
        assert!(!dir.path().join("data.json").exists());
    }

    #[test]
    fn test_unreadable_file_is_never_overwritten() {
        // Even if the caller goes on without moving the file aside.
        let (dir, file) = file_with("{ cut");
        assert!(file.load::<Value>().is_err());

        file.save(&serde_json::json!({ "new": 1 })).unwrap();

        assert_eq!(file.load::<Value>().unwrap().unwrap()["new"], 1);
        let files = siblings(&dir);
        assert_eq!(files.len(), 1);
        assert!(files[0].0.starts_with("data.json.corrupt-"), "{files:?}");
        assert_eq!(files[0].1, "{ cut");
    }

    #[test]
    fn test_file_deleted_after_loading_does_not_block_saving() {
        for content in ["{ cut", r#"{ "schemaVersion": 7 }"#] {
            let (dir, file) = file_with(content);
            let _ = file.load::<Value>();
            fs::remove_file(dir.path().join("data.json")).unwrap();
            file.save(&serde_json::json!({ "new": 1 })).unwrap();
            assert!(siblings(&dir).is_empty());
        }
    }

    #[test]
    fn test_atomic_write_leaves_no_temporary_file() {
        let (dir, _file) = file_with("old");
        atomic_write(&dir.path().join("data.json"), b"new").unwrap();
        assert_eq!(fs::read(dir.path().join("data.json")).unwrap(), b"new");
        assert!(siblings(&dir).is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn test_atomic_write_keeps_a_symbolic_link() {
        // Config files are often links into a dotfiles repository.
        let (dir, _file) = file_with("old");
        let link = dir.path().join("link.json");
        std::os::unix::fs::symlink(dir.path().join("data.json"), &link).unwrap();

        atomic_write(&link, b"new").unwrap();

        assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
        assert_eq!(fs::read(dir.path().join("data.json")).unwrap(), b"new");
    }
}
