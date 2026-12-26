//! Opening the user's data and starting the engine.
//!
//! Nothing in here may stop the app from starting: whatever fails is replaced by
//! something that works, and a message for the user is recorded. The commands
//! module hands the messages to the frontend.

use std::path::{Path, PathBuf};
use std::time::Duration;

use chrono::Local;

use crate::managers::backup_manager::BackupManager;
use crate::managers::combo_manager::ComboManager;
use crate::managers::combo_storage::ComboStorage;
use crate::managers::engine_manager::EngineManager;
use crate::managers::lifecycle_manager::{LifecycleError, LifecycleManager};
use crate::managers::preferences_manager::{PreferencesManager, MAX_BACKUPS_LIMIT};
use crate::managers::preferences_storage::PreferencesStorage;
use crate::managers::storage::{
    StorageError, BACKUPS_DIR_NAME, COMBOS_FILENAME, PREFERENCES_FILENAME,
};
use crate::managers::versioned_file::remove_old_temp_files;
use crate::models::library::ComboLibrary;
use crate::models::preferences::{PasteMethod, Preferences};

/// Everything that is read from the data directory at startup.
pub struct UserData {
    pub combos: ComboManager,
    pub preferences: PreferencesManager,
    pub backups: BackupManager,
    /// Messages for the user about problems with the files.
    pub warnings: Vec<String>,
    /// Whether a file was missing or could not be read completely. The first
    /// automatic backup is better left until the user has seen what is left of
    /// the data.
    pub recovered: bool,
}

/// Makes sure that no other instance uses the data directory `dir`. The result has
/// to be kept until the app ends.
///
/// The only error is `AlreadyRunning`. If the directory cannot be locked at all,
/// the app works without the lock.
pub fn lock_data_dir(dir: &Path) -> Result<Option<LifecycleManager>, LifecycleError> {
    match LifecycleManager::try_acquire_lock(dir) {
        Ok(lock) => Ok(Some(lock)),
        Err(LifecycleError::AlreadyRunning) => Err(LifecycleError::AlreadyRunning),
        Err(e) => {
            tracing::warn!("Another instance would not be noticed: {}", e);
            Ok(None)
        }
    }
}

/// What to tell the user if `lock_data_dir` fails.
pub fn already_running_message(dir: &Path) -> String {
    format!(
        "MuttonText is already running with the data in {}. Close it first. \
         An installed version and a development version share this data.",
        dir.display()
    )
}

/// Opens the files in the data directory `dir`.
///
/// - Single combos or preferences that are unusable are left out, and a copy of
///   the original file is kept.
/// - A file that is unusable as a whole is renamed, never deleted. The library is
///   then restored from the newest backup that has combos in it; the preferences
///   start with their defaults.
/// - A file that cannot even be opened may be fine, so it is left alone. Nothing
///   can be saved to it until the app is started again.
pub fn open_user_data(dir: &Path) -> UserData {
    let mut warnings = Vec::new();
    let mut backups = BackupManager::new(dir.join(BACKUPS_DIR_NAME));
    remove_old_temp_files(dir);
    remove_old_temp_files(&backups.backup_dir);
    let (combos, library_is_intact) = open_library(dir, &backups, &mut warnings);
    let (preferences, preferences_are_intact) = open_preferences(dir, &backups, &mut warnings);

    let recovered = !(library_is_intact && preferences_are_intact);
    if recovered {
        backups.keep_all_backups();
    }
    UserData {
        combos,
        preferences,
        backups,
        warnings,
        recovered,
    }
}

/// Returns the library and whether its file was there and readable.
fn open_library(
    dir: &Path,
    backups: &BackupManager,
    warnings: &mut Vec<String>,
) -> (ComboManager, bool) {
    let storage = ComboStorage::new(dir.join(COMBOS_FILENAME));
    let empty = || ComboLibrary::new("1.0");
    let error = match load_with_retries(|| storage.load_existing()) {
        Ok(Some(library)) => {
            let newer_version = storage.newer_version();
            if let Some(version) = newer_version {
                warnings.push(newer_version_warning(COMBOS_FILENAME, version));
            }
            let left_out = storage.left_out();
            if !left_out.is_empty() {
                let kept = newer_version.is_none().then(|| storage.keep_damaged_copy());
                warnings.push(left_out_warning(COMBOS_FILENAME, &left_out, kept));
            }
            let mut manager = ComboManager::with_library(library, storage);
            if let Err(e) = manager.save_repairs() {
                warnings.push(format!("The combo library cannot be saved: {e}"));
            }
            return (manager, left_out.is_empty());
        }
        Ok(None) => {
            // Normally the first start. But if there are backups, the library has
            // been lost, perhaps because an earlier recovery could not be saved.
            let mut manager = ComboManager::with_library(empty(), storage);
            if let Some(outcome) = restore_newest_backup(&mut manager, backups) {
                warnings.push(format!("The combo library is missing. {outcome}"));
                return (manager, false);
            }
            if let Err(e) = manager.save_repairs() {
                warnings.push(format!("The combo library cannot be saved: {e}"));
            }
            return (manager, true);
        }
        Err(e @ StorageError::Io(_)) => {
            warnings.push(unopened_warning(COMBOS_FILENAME, &e, "Your combos"));
            return (ComboManager::with_library(empty(), storage), false);
        }
        Err(e) => e,
    };

    let kept = describe_kept_file(storage.move_aside());
    let mut manager = ComboManager::with_library(empty(), storage);
    let outcome = restore_newest_backup(&mut manager, backups).unwrap_or_else(|| {
        let saved = manager.save_repairs();
        let problem = saved.err().map(|e| format!(" It cannot be saved: {e}"));
        let outcome = "There is no backup to restore, so the library is empty now.";
        outcome.to_string() + &problem.unwrap_or_default()
    });
    warnings.push(format!(
        "The combo library could not be read ({error}). {kept} {outcome}"
    ));
    (manager, false)
}

/// Restores the newest usable backup with combos and describes the result.
/// Returns `None` if there is no such backup.
fn restore_newest_backup(manager: &mut ComboManager, backups: &BackupManager) -> Option<String> {
    let list = backups
        .list_backups()
        .inspect_err(|e| tracing::warn!("Failed to list the backups: {}", e))
        .ok()?;
    let backup = list.into_iter().find(|b| b.valid && b.combo_count > 0)?;
    let time = backup.timestamp.with_timezone(&Local);
    let time = time.format("%Y-%m-%d %H:%M");

    let restored = backups
        .restore_backup(&backup.id)
        .map_err(|e| e.to_string())
        .and_then(|data| {
            let result = manager.replace_library(data.groups, data.combos);
            result.map_err(|e| e.to_string())
        });
    Some(match restored {
        Ok(0) => format!(
            "The newest backup, from {time} with {} combo(s), was restored.",
            backup.combo_count
        ),
        Ok(switched_off) => format!(
            "The newest backup, from {time} with {} combo(s), was restored; {switched_off} of \
             them are switched off because their keyword or snippet is invalid.",
            backup.combo_count
        ),
        Err(e) => format!("The backup from {time} could not be restored: {e}"),
    })
}

/// Returns the preferences and whether their file was readable.
fn open_preferences(
    dir: &Path,
    backups: &BackupManager,
    warnings: &mut Vec<String>,
) -> (PreferencesManager, bool) {
    let storage = PreferencesStorage::new(dir.join(PREFERENCES_FILENAME));
    let error = match load_with_retries(|| storage.load()) {
        Ok(preferences) => {
            let newer_version = storage.newer_version();
            if let Some(version) = newer_version {
                warnings.push(newer_version_warning(PREFERENCES_FILENAME, version));
            }
            let left_out = storage.left_out();
            if left_out.is_empty() {
                let manager = PreferencesManager::with_preferences(preferences, storage);
                return (manager, true);
            }
            let kept = newer_version.is_none().then(|| storage.keep_damaged_copy());
            warnings.push(left_out_warning(PREFERENCES_FILENAME, &left_out, kept));
            let manager = PreferencesManager::with_preferences(preferences, storage);
            // A file of a newer version stays complete until the first real change.
            if newer_version.is_none() {
                if let Err(e) = manager.save() {
                    warnings.push(format!("The preferences cannot be saved: {e}"));
                }
            }
            return (manager, false);
        }
        Err(e @ StorageError::Io(_)) => {
            warnings.push(unopened_warning(
                PREFERENCES_FILENAME,
                &e,
                "Your preferences, including the excluded applications,",
            ));
            let defaults = Preferences::default();
            return (
                PreferencesManager::with_preferences(defaults, storage),
                false,
            );
        }
        Err(e) => e,
    };

    let kept = describe_kept_file(storage.move_aside());
    // The number of backups to keep is lost as well. If it was higher than the
    // default, the next backups must not delete the ones beyond the default.
    let defaults = Preferences::default();
    let existing = backups.list_backups().unwrap_or_default();
    let existing = existing.iter().filter(|b| b.valid).count();
    let existing = u32::try_from(existing).unwrap_or(MAX_BACKUPS_LIMIT);
    let preferences = Preferences {
        max_backups: existing.clamp(defaults.max_backups, MAX_BACKUPS_LIMIT),
        ..defaults
    };

    let mut manager = PreferencesManager::with_preferences(preferences.clone(), storage);
    let saved = manager.save_and_use(preferences);
    let problem = saved
        .err()
        .map(|e| format!(" They cannot be saved: {e}"))
        .unwrap_or_default();
    warnings.push(format!(
        "The preferences could not be read ({error}). {kept} \
         The default preferences are used now, without any excluded applications.{problem}"
    ));
    (manager, false)
}

/// Reads a file. An error of the file system may go away: during login, a
/// network drive or another program can get in the way for a moment.
fn load_with_retries<T>(load: impl Fn() -> Result<T, StorageError>) -> Result<T, StorageError> {
    const RETRIES: u32 = 2;
    for _ in 0..RETRIES {
        match load() {
            Err(StorageError::Io(_)) => std::thread::sleep(Duration::from_millis(100)),
            result => return result,
        }
    }
    load()
}

fn describe_kept_file(moved: Result<PathBuf, StorageError>) -> String {
    match moved {
        Ok(path) => format!("The unreadable file was kept as {}.", path.display()),
        Err(e) => format!(
            "The unreadable file could not be renamed ({e}), so nothing can be saved until it \
             has been moved or repaired."
        ),
    }
}

/// `left_out` describes the unusable parts, `kept` is the copy of the file, if one
/// was made.
fn left_out_warning(
    file: &str,
    left_out: &[String],
    kept: Option<Result<PathBuf, StorageError>>,
) -> String {
    const MAX_DETAILS: usize = 3;
    let mut details = left_out[..left_out.len().min(MAX_DETAILS)].join("; ");
    if left_out.len() > MAX_DETAILS {
        details += &format!("; and {} more", left_out.len() - MAX_DETAILS);
    }
    let kept = match kept {
        Some(Ok(path)) => format!(" The original file was kept as {}.", path.display()),
        Some(Err(e)) => format!(" The original file could not be copied ({e})."),
        None => String::new(),
    };
    format!("Parts of {file} could not be read and were left out ({details}).{kept}")
}

/// `content` is what the user misses, in the plural.
fn unopened_warning(file: &str, error: &StorageError, content: &str) -> String {
    format!(
        "{file} could not be opened ({error}). It has not been changed. {content} are not \
         available and changes cannot be saved until the file can be opened again and \
         MuttonText has been restarted."
    )
}

fn newer_version_warning(file: &str, version: u32) -> String {
    format!(
        "{file} was written by a newer version of MuttonText. It can be used, but the first \
         change removes everything that this version does not know. The original will then be \
         kept as {file}.v{version}.bak."
    )
}

/// Loads the data into the engine and starts it. Returns messages for the user.
///
/// The engine only starts if it has the preferences: without the excluded apps
/// it would expand in password managers.
pub fn start_engine(
    engine: &EngineManager,
    combos: &ComboManager,
    preferences: &PreferencesManager,
) -> Vec<String> {
    let preferences = preferences.get();
    let started = engine
        .load_combos(&combos.active_combos())
        .and_then(|()| engine.apply_preferences(preferences))
        .and_then(|()| engine.start());
    if let Err(e) = started {
        return vec![format!("Text expansion could not be started: {e}")];
    }
    if preferences.paste_method == PasteMethod::Clipboard {
        if let Err(e) = engine.connect_clipboard() {
            return vec![format!(
                "The clipboard is not available ({e}). Until it is, snippets are typed instead \
                 of pasted."
            )];
        }
    }
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    use crate::managers::engine_manager::{EngineParts, EngineStatus};
    use crate::models::combo::{Combo, ComboBuilder};
    use crate::models::group::Group;
    use crate::platform::keyboard_hook::{KeyEvent, KeyboardHook, PlatformError};
    use crate::platform::mock::MockKeyboardHook;
    use tempfile::TempDir;

    const DAMAGED: [&[u8]; 4] = [b"", b"{ \"combos\": [", b"[]", &[0xff, 0xfe, 0x00]];

    /// A data directory with some files in it.
    fn dir_with(files: &[(&str, &[u8])]) -> TempDir {
        let dir = tempfile::tempdir().unwrap();
        for (name, content) in files {
            fs::write(dir.path().join(name), content).unwrap();
        }
        dir
    }

    fn combo(keyword: &str) -> Combo {
        ComboBuilder::new()
            .keyword(keyword)
            .snippet("text")
            .build()
            .unwrap()
    }

    fn back_up(dir: &TempDir, keywords: &[&str]) {
        let combos: Vec<Combo> = keywords.iter().map(|k| combo(k)).collect();
        BackupManager::new(dir.path().join("backups"))
            .create_backup(&combos, &[Group::new("Default")], &serde_json::json!({}))
            .unwrap();
    }

    fn keywords(data: &UserData) -> Vec<String> {
        let combos = data.combos.get_all_combos().into_iter();
        combos.map(|c| c.keyword).collect()
    }

    /// The content of the files whose names start with `prefix`.
    fn files(dir: &TempDir, prefix: &str) -> Vec<Vec<u8>> {
        let mut paths: Vec<_> = fs::read_dir(dir.path())
            .unwrap()
            .map(|entry| entry.unwrap())
            .filter(|entry| entry.file_name().to_string_lossy().starts_with(prefix))
            .map(|entry| entry.path())
            .collect();
        paths.sort();
        paths.iter().map(|path| fs::read(path).unwrap()).collect()
    }

    // ── Normal starts ───────────────────────────────────────────

    #[test]
    fn test_first_start() {
        let dir = tempfile::tempdir().unwrap();
        let data = open_user_data(&dir.path().join("muttontext"));
        assert_eq!(data.warnings, Vec::<String>::new());
        assert!(!data.recovered);
        assert_eq!(keywords(&data), Vec::<String>::new());
        assert_eq!(*data.preferences.get(), Preferences::default());
    }

    #[test]
    fn test_start_after_an_update_from_version_0_6_3() {
        let combos = include_bytes!("../tests/fixtures/combos-0.6.3.json");
        let prefs = include_bytes!("../tests/fixtures/preferences-0.6.3.json");
        let dir = dir_with(&[("combos.json", combos), ("preferences.json", prefs)]);

        for _ in 0..2 {
            let data = open_user_data(dir.path());
            assert_eq!(data.warnings, Vec::<String>::new());
            assert!(!data.recovered);
            assert_eq!(keywords(&data), ["sig", ";addr", "mtg", "agenda"]);
            assert_eq!(data.preferences.get().max_backups, 50);
        }
        assert_eq!(files(&dir, "combos.json.v1.bak"), [combos]);
    }

    // ── Damaged files ───────────────────────────────────────────

    #[test]
    fn test_damaged_library_is_kept_and_replaced_by_the_newest_good_backup() {
        for damaged in DAMAGED {
            let dir = dir_with(&[("combos.json", damaged)]);
            back_up(&dir, &["oldest"]);
            back_up(&dir, &["first", "second"]);
            // Neither of these has anything to restore.
            back_up(&dir, &[]);
            let unreadable = dir.path().join("backups/29990101_000000_000.btbackup");
            fs::write(unreadable, "{ cut").unwrap();

            let data = open_user_data(dir.path());

            assert_eq!(keywords(&data), ["first", "second"], "{damaged:?}");
            assert_eq!(files(&dir, "combos.json.corrupt-"), [damaged]);
            assert!(data.recovered);
            assert_eq!(data.warnings.len(), 1, "{:?}", data.warnings);
            for part in ["combos.json.corrupt-", "backup", "2 combo"] {
                let warning = &data.warnings[0];
                assert!(warning.contains(part), "{part:?} in {warning:?}");
            }

            // The next start is a normal one.
            let data = open_user_data(dir.path());
            assert_eq!(keywords(&data), ["first", "second"]);
            assert_eq!(data.warnings, Vec::<String>::new());
            assert!(!data.recovered);
        }
    }

    #[test]
    fn test_damaged_library_without_a_backup_starts_empty() {
        for damaged in DAMAGED {
            let dir = dir_with(&[("combos.json", damaged)]);
            let data = open_user_data(dir.path());
            assert_eq!(keywords(&data), Vec::<String>::new());
            assert_eq!(data.combos.default_group().name, "Default");
            assert_eq!(files(&dir, "combos.json.corrupt-"), [damaged]);
            assert!(data.recovered);
            assert_eq!(data.warnings.len(), 1, "{:?}", data.warnings);
            assert!(data.warnings[0].contains("empty"), "{:?}", data.warnings);
        }
    }

    #[test]
    fn test_damaged_preferences_are_kept_and_replaced_by_defaults() {
        let combos = include_bytes!("../tests/fixtures/combos-0.6.3.json");
        for damaged in DAMAGED.iter().copied().chain([&b"{\"theme\":7}"[..]]) {
            let dir = dir_with(&[("preferences.json", damaged), ("combos.json", combos)]);

            let data = open_user_data(dir.path());

            assert_eq!(*data.preferences.get(), Preferences::default());
            assert_eq!(files(&dir, "preferences.json.corrupt-"), [damaged]);
            assert!(data.recovered);
            assert_eq!(data.warnings.len(), 1, "{:?}", data.warnings);
            assert!(data.warnings[0].contains("preferences.json.corrupt-"));
            assert_eq!(keywords(&data).len(), 4);

            let data = open_user_data(dir.path());
            assert_eq!(data.warnings, Vec::<String>::new());
        }
    }

    #[test]
    fn test_only_errors_of_the_file_system_are_retried() {
        use std::cell::Cell;
        let attempts = Cell::new(0);
        let fail_until = |success: u32, error: fn() -> StorageError| {
            attempts.set(0);
            load_with_retries(|| {
                attempts.set(attempts.get() + 1);
                if attempts.get() < success {
                    return Err(error());
                }
                Ok(())
            })
        };
        let io_error = || std::io::Error::other("busy").into();
        assert!(fail_until(3, io_error).is_ok());

        assert!(fail_until(100, io_error).is_err());
        assert_eq!(attempts.get(), 3);
        assert!(fail_until(2, || StorageError::MigrationFailed("damaged".into())).is_err());
        assert_eq!(attempts.get(), 1);
    }

    #[test]
    fn test_repeated_damage_keeps_every_file() {
        let dir = tempfile::tempdir().unwrap();
        for content in ["{ one", "{ two", "{ three"] {
            fs::write(dir.path().join("combos.json"), content).unwrap();
            assert!(open_user_data(dir.path()).recovered);
        }
        let mut kept = files(&dir, "combos.json.corrupt-");
        kept.sort();
        assert_eq!(kept, [&b"{ one"[..], b"{ three", b"{ two"]);
    }

    #[test]
    fn test_no_backup_is_lost_after_a_recovery() {
        // The limit of 50 backups is in the damaged file; the default is 10.
        let dir = dir_with(&[("combos.json", b"{ cut"), ("preferences.json", b"{ cut")]);
        for _ in 0..15 {
            back_up(&dir, &["good"]);
        }

        let data = open_user_data(dir.path());
        let prefs = data.preferences.get().clone();
        data.backups
            .back_up_and_prune(&[combo("new")], &[], &prefs, None)
            .unwrap();
        assert_eq!(data.backups.list_backups().unwrap().len(), 16);

        // From the next start on, old backups are removed again, but the lost
        // setting does not remove them all at once.
        let data = open_user_data(dir.path());
        let prefs = data.preferences.get().clone();
        data.backups
            .back_up_and_prune(&[combo("new")], &[], &prefs, None)
            .unwrap();
        assert_eq!(data.backups.list_backups().unwrap().len(), 15);
    }

    #[test]
    fn test_unreadable_file_that_cannot_be_moved_is_not_overwritten() {
        // A directory with something in it stands for a file that can neither be
        // read nor replaced.
        let dir = tempfile::tempdir().unwrap();
        let blocker = dir.path().join("data");
        fs::write(&blocker, "not a directory").unwrap();

        let data = open_user_data(&blocker);

        assert_eq!(keywords(&data), Vec::<String>::new());
        assert_eq!(*data.preferences.get(), Preferences::default());
        assert!(!data.warnings.is_empty());
        assert_eq!(fs::read(&blocker).unwrap(), b"not a directory");
    }

    /// Replaces the file by a directory, which stands for a file that exists but
    /// cannot be opened. Unlike permissions, this works the same everywhere.
    fn make_unreadable(path: &Path) {
        let _ = fs::remove_file(path);
        fs::create_dir(path).unwrap();
    }

    /// How many files and directories have names that start with `prefix`.
    fn files_named(dir: &TempDir, prefix: &str) -> usize {
        let entries = fs::read_dir(dir.path()).unwrap().map(|e| e.unwrap());
        entries
            .filter(|e| e.file_name().to_string_lossy().starts_with(prefix))
            .count()
    }

    #[test]
    fn test_library_that_cannot_be_opened_is_not_touched() {
        let healthy = include_bytes!("../tests/fixtures/combos-0.6.3.json");
        let dir = tempfile::tempdir().unwrap();
        back_up(&dir, &["outdated"]);
        let path = dir.path().join("combos.json");
        make_unreadable(&path);

        let mut data = open_user_data(dir.path());

        assert!(path.is_dir(), "it must not be moved");
        assert_eq!(files_named(&dir, "combos.json"), 1);
        assert!(data.recovered);
        assert_eq!(data.warnings.len(), 1, "{:?}", data.warnings);
        assert!(data.warnings[0].contains("has not been changed"));

        // It works again while the app is running, with everything still in it.
        fs::remove_dir(&path).unwrap();
        fs::write(&path, healthy).unwrap();
        let error = data.combos.create_group("Work".into(), "".into(), true);
        assert!(error.is_err());
        assert_eq!(fs::read(&path).unwrap(), healthy);

        let data = open_user_data(dir.path());
        assert_eq!(data.warnings, Vec::<String>::new());
        assert_eq!(keywords(&data), ["sig", ";addr", "mtg", "agenda"]);
    }

    #[test]
    fn test_preferences_that_cannot_be_opened_are_not_touched() {
        let healthy = include_bytes!("../tests/fixtures/preferences-0.6.3.json");
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("preferences.json");
        make_unreadable(&path);

        let mut data = open_user_data(dir.path());

        assert!(path.is_dir(), "it must not be moved");
        assert_eq!(files_named(&dir, "preferences.json"), 1);
        assert!(data.recovered);
        assert_eq!(data.warnings.len(), 1, "{:?}", data.warnings);
        assert!(data.warnings[0].contains("has not been changed"));
        assert!(data.warnings[0].contains("excluded applications"));

        fs::remove_dir(&path).unwrap();
        fs::write(&path, healthy).unwrap();
        assert!(data.preferences.add_excluded_app("app".into()).is_err());
        assert_eq!(fs::read(&path).unwrap(), healthy);
    }

    #[test]
    fn test_missing_library_is_restored_from_a_backup() {
        // For example, the disk was full when a damaged library was replaced.
        // Without this, the next start would look like the very first one.
        let dir = tempfile::tempdir().unwrap();
        back_up(&dir, &["first", "second"]);

        let data = open_user_data(dir.path());

        assert_eq!(keywords(&data), ["first", "second"]);
        assert!(data.recovered);
        assert_eq!(data.warnings.len(), 1, "{:?}", data.warnings);
        assert!(data.warnings[0].contains("missing"), "{:?}", data.warnings);
        assert!(!open_user_data(dir.path()).recovered);
    }

    #[test]
    fn test_unusable_preference_does_not_reset_the_others() {
        // For example, a theme that only a newer version has.
        let original = br#"{ "theme": "sepia", "maxBackups": 50, "excludedApps": ["keepassxc"] }"#;
        let dir = dir_with(&[("preferences.json", original)]);

        let data = open_user_data(dir.path());

        let expected = Preferences {
            max_backups: 50,
            excluded_apps: vec!["keepassxc".into()],
            ..Default::default()
        };
        assert_eq!(*data.preferences.get(), expected);
        assert_eq!(files(&dir, "preferences.json.corrupt-"), [original]);
        assert_eq!(data.warnings.len(), 1, "{:?}", data.warnings);
        for part in ["theme", "preferences.json.corrupt-"] {
            assert!(data.warnings[0].contains(part), "{:?}", data.warnings);
        }

        let data = open_user_data(dir.path());
        assert_eq!(*data.preferences.get(), expected);
        assert_eq!(data.warnings, Vec::<String>::new());
    }

    #[test]
    fn test_unreadable_combo_does_not_cost_the_others() {
        let fixture = include_str!("../tests/fixtures/combos-0.6.3.json");
        let mut json: serde_json::Value = serde_json::from_str(fixture).unwrap();
        json["combos"][1]["matchingMode"] = "regex".into();
        let original = json.to_string();
        let dir = dir_with(&[("combos.json", original.as_bytes())]);
        back_up(&dir, &["outdated"]);

        let data = open_user_data(dir.path());

        assert_eq!(keywords(&data), ["sig", "mtg", "agenda"]);
        assert_eq!(files(&dir, "combos.json.corrupt-"), [original.as_bytes()]);
        assert!(data.recovered);
        assert_eq!(data.warnings.len(), 1, "{:?}", data.warnings);
        for part in [";addr", "combos.json.corrupt-"] {
            assert!(data.warnings[0].contains(part), "{:?}", data.warnings);
        }

        let data = open_user_data(dir.path());
        assert_eq!(keywords(&data), ["sig", "mtg", "agenda"]);
        assert_eq!(data.warnings, Vec::<String>::new());
    }

    #[test]
    fn test_library_without_any_readable_combo_is_replaced_by_the_backup() {
        let json = r#"{ "groups": [], "combos": [{ "keyword": "sig" }, 7] }"#;
        let dir = dir_with(&[("combos.json", json.as_bytes())]);
        back_up(&dir, &["good"]);
        let data = open_user_data(dir.path());
        assert_eq!(keywords(&data), ["good"]);
        assert_eq!(files(&dir, "combos.json.corrupt-"), [json.as_bytes()]);
    }

    // ── Files of a newer version ────────────────────────────────

    #[test]
    fn test_files_of_a_newer_version_are_used_and_kept() {
        let mut library = ComboLibrary::new("1.0");
        let mut group = Group::new("Default");
        group.is_default = true;
        let mut sig = combo("sig");
        sig.group_id = group.id;
        library.add_group(group);
        library.add_combo(sig);
        let mut json = serde_json::to_value(&library).unwrap();
        json["schemaVersion"] = 99.into();
        json["fromTheFuture"] = true.into();
        let combos = json.to_string();
        let prefs = r#"{ "schemaVersion": 98, "theme": "dark", "fromTheFuture": 1 }"#;
        let dir = dir_with(&[
            ("combos.json", combos.as_bytes()),
            ("preferences.json", prefs.as_bytes()),
        ]);

        let mut data = open_user_data(dir.path());

        assert_eq!(keywords(&data), ["sig"]);
        assert!(!data.recovered);
        assert_eq!(data.warnings.len(), 2, "{:?}", data.warnings);
        assert!(data.warnings.iter().all(|w| w.contains("newer version")));
        assert_eq!(files(&dir, "combos.json"), [combos.as_bytes()]);
        assert_eq!(files(&dir, "preferences.json"), [prefs.as_bytes()]);

        let id = data.combos.get_all_combos()[0].id;
        data.combos.toggle_combo(id).unwrap();
        data.combos.toggle_combo(id).unwrap();
        data.preferences.reset_to_defaults().unwrap();
        assert_eq!(files(&dir, "combos.json.v99"), [combos.as_bytes()]);
        assert_eq!(files(&dir, "preferences.json.v98"), [prefs.as_bytes()]);
    }

    #[test]
    fn test_unusable_parts_of_a_newer_version_wait_for_the_first_change() {
        // Someone tries an older version for a moment. Going back to the newer
        // one must not cost them what only that version can read.
        let fixture = include_str!("../tests/fixtures/combos-0.6.3.json");
        let mut json: serde_json::Value = serde_json::from_str(fixture).unwrap();
        json["schemaVersion"] = 99.into();
        json["groups"][0]["isDefault"] = true.into();
        json["combos"][1]["matchingMode"] = "regex".into();
        let combos = json.to_string();
        let prefs = r#"{ "schemaVersion": 98, "theme": "sepia", "maxBackups": 50 }"#;
        let dir = dir_with(&[
            ("combos.json", combos.as_bytes()),
            ("preferences.json", prefs.as_bytes()),
        ]);

        for _ in 0..2 {
            let data = open_user_data(dir.path());
            assert_eq!(keywords(&data), ["sig", "mtg", "agenda"]);
            assert_eq!(data.preferences.get().max_backups, 50);
            for part in [";addr", "theme"] {
                let found = data.warnings.iter().any(|w| w.contains(part));
                assert!(found, "{:?}", data.warnings);
            }
            assert_eq!(files(&dir, "combos.json"), [combos.as_bytes()]);
            assert_eq!(files(&dir, "preferences.json"), [prefs.as_bytes()]);
        }

        let mut data = open_user_data(dir.path());
        data.combos
            .create_group("Work 2".into(), "".into(), true)
            .unwrap();
        data.preferences.reset_to_defaults().unwrap();
        assert_eq!(files(&dir, "combos.json.v99"), [combos.as_bytes()]);
        assert_eq!(files(&dir, "preferences.json.v98"), [prefs.as_bytes()]);
    }

    // ── Single instance ─────────────────────────────────────────

    #[test]
    fn test_second_instance_is_recognised_before_it_touches_a_file() {
        let combos = include_bytes!("../tests/fixtures/combos-0.6.3.json");
        let dir = dir_with(&[("combos.json", combos)]);
        let first = lock_data_dir(dir.path()).unwrap();
        assert!(first.is_some());
        let _data = open_user_data(dir.path());

        let second = lock_data_dir(dir.path());
        assert!(matches!(second, Err(LifecycleError::AlreadyRunning)));
        drop(first);
        assert!(lock_data_dir(dir.path()).unwrap().is_some());
    }

    #[test]
    fn test_message_about_another_instance_says_what_they_share() {
        let message = already_running_message(Path::new("/home/me/.config/muttontext"));
        assert!(message.contains("already running"), "{message}");
        assert!(message.contains("/home/me/.config/muttontext"), "{message}");
        assert!(message.contains("development"), "{message}");
    }

    #[test]
    fn test_directory_that_cannot_be_locked_does_not_prevent_the_start() {
        let dir = dir_with(&[("file", b"")]);
        let lock = lock_data_dir(&dir.path().join("file"));
        assert!(matches!(lock, Ok(None)), "{lock:?}");
    }

    // ── Engine ──────────────────────────────────────────────────

    struct BrokenHook;

    impl KeyboardHook for BrokenHook {
        fn start(
            &mut self,
            _callback: Box<dyn Fn(KeyEvent) + Send + Sync>,
        ) -> Result<(), PlatformError> {
            Err(PlatformError::PermissionDenied("no access".into()))
        }
        fn stop(&mut self) -> Result<(), PlatformError> {
            Err(PlatformError::NotRunning)
        }
        fn is_running(&self) -> bool {
            false
        }
    }

    /// An engine without a clipboard.
    fn engine() -> EngineManager {
        EngineManager::with_parts(EngineParts::mock(&MockKeyboardHook::new()))
    }

    fn sample_data(paste_method: PasteMethod) -> (TempDir, UserData) {
        let combos = include_bytes!("../tests/fixtures/combos-0.6.3.json");
        let dir = dir_with(&[("combos.json", combos)]);
        let mut data = open_user_data(dir.path());
        let prefs = Preferences {
            paste_method,
            excluded_apps: vec!["keepass".into()],
            ..Default::default()
        };
        data.preferences.update(prefs).unwrap();
        (dir, data)
    }

    #[test]
    fn test_engine_starts_with_active_combos_and_preferences() {
        let (_dir, data) = sample_data(PasteMethod::SimulateKeystrokes);
        let engine = engine();

        let warnings = start_engine(&engine, &data.combos, &data.preferences);

        assert_eq!(warnings, Vec::<String>::new());
        assert_eq!(engine.status().unwrap(), EngineStatus::Running);
        assert!(engine.match_for_testing("sig", None).is_some());
        assert!(engine.match_for_testing("sig", Some("KeePassXC")).is_none());
        // In a disabled group.
        assert!(engine.match_for_testing("mtg", None).is_none());
    }

    #[test]
    fn test_missing_clipboard_is_only_a_warning() {
        let (_dir, data) = sample_data(PasteMethod::Clipboard);
        let engine = engine();
        let warnings = start_engine(&engine, &data.combos, &data.preferences);
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].contains("no display"), "{warnings:?}");
        assert_eq!(engine.status().unwrap(), EngineStatus::Running);
    }

    #[test]
    fn test_engine_that_cannot_start_stays_stopped_with_a_warning() {
        let (_dir, data) = sample_data(PasteMethod::SimulateKeystrokes);
        let engine = EngineManager::with_parts(EngineParts {
            create_hook: Box::new(|| Box::new(BrokenHook)),
            ..EngineParts::mock(&MockKeyboardHook::new())
        });
        let warnings = start_engine(&engine, &data.combos, &data.preferences);
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].contains("could not be started"), "{warnings:?}");
        assert_eq!(engine.status().unwrap(), EngineStatus::Stopped);
    }

    #[test]
    fn test_unusable_engine_gives_one_warning() {
        let (_dir, data) = sample_data(PasteMethod::SimulateKeystrokes);
        let engine = engine();
        engine.break_for_testing();
        let warnings = start_engine(&engine, &data.combos, &data.preferences);
        assert_eq!(warnings.len(), 1, "{warnings:?}");
    }
}
