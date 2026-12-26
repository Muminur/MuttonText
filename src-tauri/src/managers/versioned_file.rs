//! Reading and writing the JSON files that hold the user's data.
//!
//! `ComboStorage` and `PreferencesStorage` both use `VersionedFile`, so the rules
//! that keep a file from being lost exist only once.

use std::cell::{Cell, RefCell};
use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use chrono::Utc;
use serde::Serialize;
use serde_json::Value;
use uuid::Uuid;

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
    /// Parts of its content are unusable: keep a copy.
    KeepDamagedCopy,
    /// Its content is unusable: move it aside.
    MoveAside,
    /// It could not be opened. It may well be intact, so leave it alone.
    Refuse,
}

/// A JSON file with a format version.
///
/// A file with unusable content or another format version is never simply
/// overwritten: the next `save` first moves it aside or copies it. A file that
/// could not even be opened is not replaced at all until `load` succeeds.
pub(crate) struct VersionedFile {
    path: PathBuf,
    version: u32,
    migrate_step: MigrationStep,
    protection: Cell<Protection>,
    left_out: RefCell<Vec<String>>,
}

impl VersionedFile {
    pub fn new(path: PathBuf, version: u32, migrate_step: MigrationStep) -> Self {
        Self {
            path,
            version,
            migrate_step,
            protection: Cell::new(Protection::None),
            left_out: RefCell::default(),
        }
    }

    /// Reads the file, upgrading data of an older version. Returns `None` if
    /// there is no file. This does not write anything.
    ///
    /// `parse` may leave out unusable parts of the content. It adds a description
    /// of each to the list, see `left_out`.
    pub fn load_with<T>(
        &self,
        parse: impl FnOnce(Value, &mut Vec<String>) -> Result<T, serde_json::Error>,
    ) -> Result<Option<T>, StorageError> {
        self.left_out.take();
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
        let mut left_out = Vec::new();
        let value = parse(json, &mut left_out)?;

        self.protection.set(if version != self.version {
            Protection::KeepCopy(version)
        } else if !left_out.is_empty() {
            Protection::KeepDamagedCopy
        } else {
            Protection::None
        });
        self.left_out.replace(left_out);
        Ok(Some(value))
    }

    /// Like `load_with`, for looking at a file again that is already in use. If it
    /// cannot be opened at the moment, that must not prevent the next `save`. And
    /// if it could not be opened before, it still must not be replaced.
    pub fn reload_with<T>(
        &self,
        parse: impl FnOnce(Value, &mut Vec<String>) -> Result<T, serde_json::Error>,
    ) -> Result<Option<T>, StorageError> {
        let before = self.protection.get();
        let result = self.load_with(parse);
        if [before, self.protection.get()].contains(&Protection::Refuse) {
            self.protection.set(before);
        }
        result
    }

    /// Reads the raw content. This takes no lock: the file is only ever replaced
    /// as a whole, and a file system without locks must not make it look damaged.
    fn read(&self) -> Result<Option<Vec<u8>>, StorageError> {
        self.protection.set(Protection::Refuse);
        match fs::read(&self.path) {
            Ok(content) => Ok(Some(content)),
            // A link that leads nowhere is different from no file: the drive with
            // the file may not be mounted yet.
            Err(e) if e.kind() == ErrorKind::NotFound && !is_link(&self.path) => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    /// Descriptions of the parts of the loaded file that were unusable.
    pub fn left_out(&self) -> Vec<String> {
        self.left_out.borrow().clone()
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
    /// file with unusable content, so that the user can still repair it.
    pub fn move_aside(&self) -> Result<PathBuf, StorageError> {
        let time = Utc::now().format("%Y%m%d-%H%M%S");
        let target = self.sibling(
            |number| format!("corrupt-{time}{number}"),
            |path| !path.exists(),
        );
        fs::rename(&self.path, &target)?;
        self.protection.set(Protection::None);
        Ok(target)
    }

    /// Copies the file to a new, timestamped name next to it. Use this for a file
    /// that is only partly usable.
    pub fn keep_damaged_copy(&self) -> Result<PathBuf, StorageError> {
        let time = Utc::now().format("%Y%m%d-%H%M%S");
        let target = self.keep_copy(|number| format!("corrupt-{time}{number}"))?;
        if self.protection.get() == Protection::KeepDamagedCopy {
            self.protection.set(Protection::None);
        }
        Ok(target)
    }

    /// Does what has to happen before the file may be replaced.
    fn protect(&self) -> Result<(), StorageError> {
        let result = match self.protection.get() {
            Protection::None => return Ok(()),
            Protection::Refuse => {
                let name = self.path.file_name().unwrap_or(self.path.as_os_str());
                let name = name.to_string_lossy().into_owned();
                return Err(StorageError::NotReplaceable(name));
            }
            Protection::KeepCopy(version) => {
                self.keep_copy(|number| format!("v{version}{number}.bak"))
            }
            Protection::KeepDamagedCopy => self.keep_damaged_copy(),
            Protection::MoveAside => self.move_aside(),
        };
        match result {
            // The user may have removed the file in the meantime.
            Err(StorageError::Io(e)) if e.kind() == ErrorKind::NotFound => {}
            result => drop(result?),
        }
        self.protection.set(Protection::None);
        Ok(())
    }

    /// Copies the file and returns the path of the copy. An identical one is used
    /// again: it is from an earlier attempt to save that did not get further.
    fn keep_copy(&self, suffix: impl Fn(&str) -> String) -> Result<PathBuf, StorageError> {
        let content = fs::read(&self.path)?;
        let is_same = |path: &Path| fs::read(path).is_ok_and(|other| other == content);
        let target = self.sibling(suffix, |path| !path.exists() || is_same(path));
        if !target.exists() {
            tracing::info!("Copying {:?} to {:?}", self.path, target);
            write_new_file(&target, &content, &self.path)?;
        }
        Ok(target)
    }

    /// Returns the first path next to the file that is `usable`. `suffix` gets ""
    /// at first, then "-2", "-3" and so on.
    fn sibling(&self, suffix: impl Fn(&str) -> String, usable: impl Fn(&Path) -> bool) -> PathBuf {
        let sibling = |number: &str| {
            let mut path = self.path.clone().into_os_string();
            path.push(".");
            path.push(suffix(number));
            PathBuf::from(path)
        };
        let mut path = sibling("");
        let mut number = 2;
        while !usable(&path) {
            path = sibling(&format!("-{number}"));
            number += 1;
        }
        path
    }
}

fn is_link(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|metadata| metadata.is_symlink())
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

/// Writes data to a file atomically: other programs, and this one after a power
/// failure, find either the old or the new content.
///
/// The data goes to a temporary file in the same directory, which then takes the
/// place of the file. Its name is unique, so that two running instances of the
/// app cannot write into the same one.
///
/// If the path is a symbolic link, the file it points to is replaced.
pub(crate) fn atomic_write(path: &Path, data: &[u8]) -> Result<(), StorageError> {
    let path = &fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let directory = path.parent().unwrap_or(Path::new(""));
    fs::create_dir_all(directory)?;

    let mut tmp_path = path.clone().into_os_string();
    tmp_path.push(format!(".{}.{TEMP_EXTENSION}", Uuid::new_v4()));
    let tmp_path = PathBuf::from(tmp_path);

    write_new_file(&tmp_path, data, path)?;
    if let Err(e) = fs::rename(&tmp_path, path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(e.into());
    }

    // On Unix, the new name only survives a power failure once the directory has
    // been written. The file is in place already, so this is not a failed write.
    if cfg!(unix) {
        if let Err(e) = File::open(directory).and_then(|directory| directory.sync_all()) {
            tracing::debug!("Failed to sync {:?}: {}", directory, e);
        }
    }
    Ok(())
}

/// Creates a file and waits until it is on the disk. It gets the permissions of
/// the file `like`, if that exists. Nothing is left behind if this fails.
fn write_new_file(path: &Path, data: &[u8], like: &Path) -> io::Result<()> {
    let mut file = File::create_new(path)?;
    let result = (|| {
        // Before there is anything to read in it. On Windows, this could only
        // make the file read-only. Not every file system supports it.
        if cfg!(unix) {
            if let Ok(metadata) = fs::metadata(like) {
                let _ = file.set_permissions(metadata.permissions());
            }
        }
        file.write_all(data)?;
        file.sync_all()
    })();
    drop(file);
    result.inspect_err(|_| {
        let _ = fs::remove_file(path);
    })
}

const TEMP_EXTENSION: &str = "tmp";

/// Removes the temporary files of `atomic_write` that a crash left in `directory`.
/// Those of the last hour stay: another instance could be using them.
pub(crate) fn remove_old_temp_files(directory: &Path) {
    const MIN_AGE: Duration = Duration::from_secs(60 * 60);
    let is_temp_file = |path: &Path| {
        let id = path.file_stem().map(Path::new).and_then(Path::extension);
        path.extension() == Some(OsStr::new(TEMP_EXTENSION))
            && id
                .and_then(OsStr::to_str)
                .is_some_and(|id| Uuid::parse_str(id).is_ok())
    };
    let is_old = |path: &Path| {
        let modified = fs::metadata(path).and_then(|metadata| metadata.modified());
        modified.is_ok_and(|time| time.elapsed().is_ok_and(|age| age >= MIN_AGE))
    };
    let entries = fs::read_dir(directory).into_iter().flatten().flatten();
    for path in entries.map(|entry| entry.path()) {
        if is_temp_file(&path) && is_old(&path) {
            if let Err(e) = fs::remove_file(&path) {
                tracing::warn!("Failed to remove {:?}: {}", path, e);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::de::DeserializeOwned;
    use tempfile::TempDir;

    impl VersionedFile {
        fn load<T: DeserializeOwned>(&self) -> Result<Option<T>, StorageError> {
            self.load_with(|json, _| serde_json::from_value(json))
        }
    }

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
    fn test_file_that_could_not_be_opened_is_never_replaced() {
        // A directory stands for a file that exists but cannot be read, for
        // example because of its permissions or because another program has it.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("data.json");
        fs::create_dir(&path).unwrap();
        let file = VersionedFile::new(path.clone(), 2, step);
        assert!(matches!(file.load::<Value>(), Err(StorageError::Io(_))));

        // The problem goes away, and the file turns out to be fine.
        let healthy = r#"{ "schemaVersion": 2, "new": "precious" }"#;
        fs::remove_dir(&path).unwrap();
        fs::write(&path, healthy).unwrap();

        assert!(file.save(&serde_json::json!({ "new": 1 })).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), healthy);
        assert!(siblings(&dir).is_empty());

        // Loading it lifts the ban.
        let json: Value = file.load().unwrap().unwrap();
        assert_eq!(json["new"], "precious");
        file.save(&json).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn test_dangling_link_is_not_a_missing_file() {
        // The drive with the file is not mounted. An empty library must not take
        // the place of the link.
        let dir = tempfile::tempdir().unwrap();
        let link = dir.path().join("data.json");
        std::os::unix::fs::symlink(dir.path().join("unmounted/data.json"), &link).unwrap();
        let file = VersionedFile::new(link.clone(), 2, step);

        assert!(matches!(file.load::<Value>(), Err(StorageError::Io(_))));
        assert!(file.save(&serde_json::json!({ "new": 1 })).is_err());
        assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
    }

    #[test]
    fn test_copy_from_a_failed_save_is_not_made_again() {
        // The app was closed after copying the file, but before replacing it.
        let original = r#"{ "schemaVersion": 7, "new": 2 }"#;
        let (dir, file) = file_with(original);
        fs::write(dir.path().join("data.json.v7.bak"), original).unwrap();

        let json: Value = file.load().unwrap().unwrap();
        file.save(&json).unwrap();

        let copy = ("data.json.v7.bak".to_string(), original.to_string());
        assert_eq!(siblings(&dir), [copy]);
    }

    #[test]
    fn test_atomic_write_does_not_share_its_temporary_file() {
        // Another instance of the app is in the middle of writing.
        let (dir, _file) = file_with("old");
        let other = dir.path().join("data.tmp");
        fs::write(&other, "half of the other inst").unwrap();

        atomic_write(&dir.path().join("data.json"), b"new").unwrap();

        assert_eq!(fs::read(dir.path().join("data.json")).unwrap(), b"new");
        assert_eq!(fs::read(&other).unwrap(), b"half of the other inst");
    }

    #[test]
    fn test_failed_atomic_write_leaves_nothing_behind() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("data.json");
        fs::create_dir(&path).unwrap();
        fs::write(path.join("content"), "").unwrap();

        assert!(atomic_write(&path, b"new").is_err());

        assert!(path.join("content").exists());
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn test_atomic_write_keeps_the_permissions() {
        use std::os::unix::fs::PermissionsExt;
        let (dir, _file) = file_with("old");
        let path = dir.path().join("data.json");
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();

        atomic_write(&path, b"new").unwrap();

        let mode = fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    #[test]
    fn test_partly_usable_file_is_copied_before_the_first_save() {
        let original = r#"{ "schemaVersion": 2, "new": 1, "bad": true }"#;
        let (dir, file) = file_with(original);
        let without_bad = |mut json: Value, left_out: &mut Vec<String>| {
            if json.as_object_mut().unwrap().remove("bad").is_some() {
                left_out.push("bad".to_string());
            }
            Ok(json)
        };

        let json = file.load_with(without_bad).unwrap().unwrap();
        assert_eq!(file.left_out(), ["bad"]);
        file.save(&json).unwrap();
        file.save(&json).unwrap();

        let files = siblings(&dir);
        assert_eq!(files.len(), 1, "{files:?}");
        assert!(files[0].0.starts_with("data.json.corrupt-"), "{files:?}");
        assert_eq!(files[0].1, original);
        file.load_with(without_bad).unwrap();
        assert_eq!(file.left_out(), Vec::<String>::new());
    }

    #[test]
    fn test_only_old_temporary_files_of_this_app_are_removed() {
        let dir = tempfile::tempdir().unwrap();
        let hours_ago =
            |hours: u64| std::time::SystemTime::now() - Duration::from_secs(hours * 3600);
        let id = Uuid::new_v4();
        for (name, hours) in [
            (format!("combos.json.{id}.tmp"), 2),
            (format!("combos.json.{}.tmp", Uuid::new_v4()), 0),
            ("notes.tmp".to_string(), 2),
            ("combos.json.tmp".to_string(), 2),
            (format!("combos.json.{id}"), 2),
        ] {
            let file = File::create(dir.path().join(name)).unwrap();
            file.set_modified(hours_ago(hours)).unwrap();
        }

        remove_old_temp_files(dir.path());

        assert!(!dir.path().join(format!("combos.json.{id}.tmp")).exists());
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 4);
        remove_old_temp_files(&dir.path().join("missing"));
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
