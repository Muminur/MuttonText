//! The managed state of the library and the preferences.
//!
//! The running engine works on its own copy of both. The managers are therefore
//! private to this module: commands can look at them with `read`, but the only
//! way to change them is `change`, which also updates the engine. A new command
//! cannot forget it.
//!
//! # Lock order
//!
//! 1. the mutex in `EngineState`
//! 2. one of the mutexes of `ComboManager`, `PreferencesManager` and
//!    `BackupManager`; never two of them at the same time
//! 3. the locks inside `EngineManager`, which the keyboard hook takes as well
//!
//! The mutex of a manager is released before the engine is called, so reading the
//! library never waits for the engine. Holding the mutex in
//! `EngineState` from the change (or, for combos, from reading the active ones)
//! until the engine has it keeps two concurrent changes from reaching the
//! engine in the wrong order.

use std::sync::{Mutex, MutexGuard};

use crate::managers::combo_manager::{ComboManager, ComboManagerError};
use crate::managers::preferences_manager::{PreferencesError, PreferencesManager};
use uuid::Uuid;

use super::engine_commands::EngineState;
use super::error::CommandError;

/// Locks a mutex, even if an earlier command panicked while it had it. That is
/// safe here: a manager only takes over a change after saving it, so it still has
/// the state from before the failed command.
pub(super) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| {
        tracing::error!("Continuing after a panic in an earlier command");
        mutex.clear_poison();
        poisoned.into_inner()
    })
}

/// The combo library.
pub struct AppState {
    combo_manager: Mutex<ComboManager>,
}

impl AppState {
    pub fn new(combo_manager: ComboManager) -> Self {
        Self {
            combo_manager: Mutex::new(combo_manager),
        }
    }

    /// Looks at the library.
    pub fn read<T>(&self, read: impl FnOnce(&ComboManager) -> T) -> Result<T, CommandError> {
        Ok(read(&lock(&self.combo_manager)))
    }

    /// Changes the library and updates the engine.
    pub fn change<T>(
        &self,
        engine: &EngineState,
        change: impl FnOnce(&mut ComboManager) -> Result<T, ComboManagerError>,
    ) -> Result<T, CommandError> {
        let (value, engine_updated) = self.change_and_report(engine, change)?;
        engine_updated?;
        Ok(value)
    }

    /// Like `change`, but tells apart whether the change failed or whether it
    /// was saved and only the engine could not be updated.
    pub fn change_and_report<T>(
        &self,
        engine: &EngineState,
        change: impl FnOnce(&mut ComboManager) -> Result<T, ComboManagerError>,
    ) -> Result<(T, Result<(), CommandError>), CommandError> {
        let value = change(&mut lock(&self.combo_manager))?;
        Ok((value, self.update_engine(engine)))
    }

    /// Counts an expansion of a combo, but only in memory. The engine has no use
    /// for the counts.
    pub fn record_use(&self, id: Uuid) -> Result<(), CommandError> {
        lock(&self.combo_manager).record_use(id);
        Ok(())
    }

    /// Saves the expansions that have been counted, if there are new ones.
    pub fn save_uses(&self) -> Result<(), CommandError> {
        Ok(lock(&self.combo_manager).save_uses()?)
    }

    fn update_engine(&self, engine: &EngineState) -> Result<(), CommandError> {
        let engine = lock(&engine.engine);
        let combos = self.read(|manager| manager.active_combos())?;
        engine.load_combos(&combos).map_err(|e| CommandError {
            code: "ENGINE_ERROR".to_string(),
            message: format!(
                "The change was saved, but expansion still uses the previous combos: {e}"
            ),
        })
    }
}

/// The user's preferences.
pub struct PreferencesState {
    preferences_manager: Mutex<PreferencesManager>,
}

impl PreferencesState {
    pub fn new(preferences_manager: PreferencesManager) -> Self {
        Self {
            preferences_manager: Mutex::new(preferences_manager),
        }
    }

    /// Looks at the preferences.
    pub fn read<T>(&self, read: impl FnOnce(&PreferencesManager) -> T) -> Result<T, CommandError> {
        Ok(read(&lock(&self.preferences_manager)))
    }

    /// Changes the preferences and applies them to the engine. If the engine
    /// does not accept them, the change is undone.
    pub fn change<T>(
        &self,
        engine: &EngineState,
        change: impl FnOnce(&mut PreferencesManager) -> Result<T, PreferencesError>,
    ) -> Result<T, CommandError> {
        let engine = lock(&engine.engine);
        let mut manager = lock(&self.preferences_manager);
        let before = manager.get().clone();
        let value = change(&mut manager)?;
        let after = manager.get().clone();
        drop(manager);

        if let Err(e) = engine.apply_preferences(&after) {
            // Nobody else can have changed them: that takes the engine mutex.
            if let Err(e) = lock(&self.preferences_manager).save_and_use(before.clone()) {
                tracing::error!("Failed to undo a change to the preferences: {}", e);
            }
            // In case only a part has been applied.
            let _ = engine.apply_preferences(&before);
            return Err(CommandError {
                code: "ENGINE_ERROR".to_string(),
                message: format!("The preferences were not changed: {e}"),
            });
        }
        Ok(value)
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_app::TestApp;
    use super::*;
    use crate::managers::combo_manager::ComboChanges;
    use crate::managers::engine_manager::EngineManager;
    use crate::managers::import_manager::{ConflictResolution, ParsedImport};
    use crate::models::combo::{Combo, ComboBuilder};
    use crate::models::group::Group;
    use crate::models::preferences::{PasteMethod, Preferences};

    /// IDs that the operations below work on.
    #[derive(Clone, Copy)]
    struct Ids {
        sig: Uuid,
        off: Uuid,
        in_work: Uuid,
        in_disabled: Uuid,
        work: Uuid,
        disabled: Uuid,
    }

    /// "sig" and the switched-off "off" are in the default group, "job" is in
    /// the group Work and "old" in a disabled group.
    fn sample_app() -> (TestApp, Ids) {
        let t = TestApp::new();
        let ids = t.change(|m| {
            let work = m.create_group("Work".into(), "".into(), true)?.id;
            let disabled = m.create_group("Disabled".into(), "".into(), true)?.id;
            let default = m.default_group().id;
            let mut add = |keyword: &str, group| {
                TestApp::create(m, keyword, keyword, group).map(|combo| combo.id)
            };
            let ids = Ids {
                sig: add("sig", default)?,
                off: add("off", default)?,
                in_work: add("job", work)?,
                in_disabled: add("old", disabled)?,
                work,
                disabled,
            };
            m.toggle_combo(ids.off)?;
            m.toggle_group(disabled)?;
            Ok(ids)
        });
        (t, ids.unwrap())
    }

    /// The typed keywords that the engine expands.
    fn expanding(t: &TestApp) -> Vec<&'static str> {
        ["sig", "off", "job", "old", "new"]
            .into_iter()
            .filter(|keyword| t.expand(keyword, None).is_some())
            .collect()
    }

    fn parsed(keyword: &str) -> ParsedImport {
        let combo = Combo {
            keyword: keyword.into(),
            ..ComboBuilder::new()
                .keyword("aa")
                .snippet("imported")
                .build()
                .unwrap()
        };
        ParsedImport {
            combos: vec![combo],
            groups: vec![],
            skipped_count: 0,
            errors: vec![],
        }
    }

    /// Every public method of `ComboManager` that changes the library. When a
    /// method is added there, add it here as well.
    #[test]
    fn test_every_change_to_the_library_reaches_the_engine() {
        type Operation = fn(&mut ComboManager, Ids) -> Result<(), ComboManagerError>;
        let cases: [(&str, Operation, &[&str]); 22] = [
            ("no change", |_, _| Ok(()), &["sig", "job"]),
            (
                "create_combo",
                |m, ids| TestApp::create(m, "new", "text", ids.work).map(drop),
                &["sig", "job", "new"],
            ),
            (
                "update_combo keyword",
                |m, ids| {
                    let keyword = Some("new".into());
                    let changes = ComboChanges {
                        keyword,
                        ..Default::default()
                    };
                    m.update_combo(ids.sig, changes).map(drop)
                },
                &["job", "new"],
            ),
            (
                "update_combo group",
                |m, ids| {
                    let changes = ComboChanges {
                        group_id: Some(ids.disabled),
                        ..Default::default()
                    };
                    m.update_combo(ids.sig, changes).map(drop)
                },
                &["job"],
            ),
            ("delete_combo", |m, ids| m.delete_combo(ids.sig), &["job"]),
            (
                "duplicate_combo",
                |m, ids| m.duplicate_combo(ids.sig).map(drop),
                &["sig", "job"],
            ),
            (
                "toggle_combo on",
                |m, ids| m.toggle_combo(ids.off).map(drop),
                &["sig", "off", "job"],
            ),
            (
                "toggle_combo off",
                |m, ids| m.toggle_combo(ids.in_work).map(drop),
                &["sig"],
            ),
            (
                "move_combo_to_group disabled",
                |m, ids| m.move_combo_to_group(ids.sig, ids.disabled),
                &["job"],
            ),
            (
                "move_combo_to_group enabled",
                |m, ids| m.move_combo_to_group(ids.in_disabled, ids.work),
                &["sig", "job", "old"],
            ),
            (
                "toggle_group off",
                |m, ids| m.toggle_group(ids.work).map(drop),
                &["sig"],
            ),
            (
                "toggle_group on",
                |m, ids| m.toggle_group(ids.disabled).map(drop),
                &["sig", "job", "old"],
            ),
            (
                "delete_group",
                |m, ids| m.delete_group(ids.disabled),
                &["sig", "job"],
            ),
            (
                "create_group",
                |m, _| m.create_group("New".into(), "".into(), true).map(drop),
                &["sig", "job"],
            ),
            (
                "update_group",
                |m, ids| {
                    m.update_group(ids.work, Some("New".into()), None, None)
                        .map(drop)
                },
                &["sig", "job"],
            ),
            (
                "update_group enabled",
                |m, ids| m.update_group(ids.work, None, None, Some(false)).map(drop),
                &["sig"],
            ),
            (
                "create_combo disabled",
                |m, ids| {
                    let combo = ComboBuilder::new().keyword("new").snippet("text");
                    m.create_combo(combo.group_id(ids.work).enabled(false))
                        .map(drop)
                },
                &["sig", "job"],
            ),
            (
                "set_combos_enabled on",
                |m, ids| {
                    m.set_combos_enabled(&[ids.sig, ids.off, ids.in_disabled], true)
                        .map(drop)
                },
                &["sig", "off", "job"],
            ),
            (
                "set_combos_enabled off",
                |m, ids| m.set_combos_enabled(&[ids.sig, ids.off], false).map(drop),
                &["job"],
            ),
            (
                "reorder_groups",
                |m, ids| m.reorder_groups(&[ids.work, ids.disabled, m.default_group().id]),
                &["sig", "job"],
            ),
            (
                "import",
                |m, _| m.import(parsed("new"), ConflictResolution::Skip).map(drop),
                &["sig", "job", "new"],
            ),
            (
                "replace_library",
                |m, _| {
                    m.replace_library(vec![Group::new("Default")], parsed("new").combos)
                        .map(drop)
                },
                &["new"],
            ),
        ];
        for (name, operation, expected) in cases {
            let (t, ids) = sample_app();
            t.change(|m| operation(m, ids)).unwrap();
            assert_eq!(expanding(&t), expected, "{name}");
            // The engine agrees with what a restart would load.
            let active = t.app.read(|m| m.active_combos()).unwrap();
            assert_eq!(active.len(), expected.len(), "{name}");
        }
    }

    #[test]
    fn test_failed_change_does_not_touch_the_engine() {
        let (t, ids) = sample_app();
        let error = t.change(|m| m.move_combo_to_group(ids.sig, Uuid::nil()));
        assert_eq!(error.unwrap_err().code, "GROUP_NOT_FOUND");
        assert_eq!(expanding(&t), ["sig", "job"]);
    }

    #[test]
    fn test_saved_change_with_a_broken_engine_is_reported() {
        let (t, ids) = sample_app();
        t.engine.engine.lock().unwrap().break_for_testing();
        let result = t
            .app
            .change_and_report(&t.engine, |m| m.delete_combo(ids.sig))
            .unwrap();
        assert_eq!(result.1.unwrap_err().code, "ENGINE_ERROR");
        assert_eq!(t.keywords_on_disk(), ["off", "job", "old"]);
    }

    #[test]
    fn test_excluded_apps_take_effect_at_once() {
        let (t, _) = sample_app();
        assert!(t.expand("sig", Some("KeePassXC")).is_some());

        t.change_prefs(|m| m.add_excluded_app("keepass".into()))
            .unwrap();
        assert!(t.expand("sig", Some("KeePassXC")).is_none());
        assert!(t.expand("sig", Some("gedit")).is_some());

        assert!(t
            .change_prefs(|m| m.remove_excluded_app("keepass"))
            .unwrap());
        assert!(t.expand("sig", Some("KeePassXC")).is_some());
    }

    #[test]
    fn test_every_change_to_the_preferences_reaches_the_engine() {
        let (t, _) = sample_app();
        let paused = Preferences {
            enabled: false,
            paste_method: PasteMethod::SimulateKeystrokes,
            ..Default::default()
        };
        t.change_prefs(|m| m.update(paused)).unwrap();
        assert_eq!(expanding(&t), Vec::<&str>::new());

        t.change_prefs(|m| m.reset_to_defaults()).unwrap();
        assert_eq!(expanding(&t), ["sig", "job"]);
    }

    /// The window sends all preferences back when the user saves the settings, but
    /// it may have read them before a version was skipped.
    #[test]
    fn test_skipped_version_is_kept_until_a_reset() {
        let (t, _) = sample_app();
        t.change_prefs(|m| m.skip_update_version("9.9.9".into()))
            .unwrap();
        let settings = Preferences {
            play_sound: true,
            ..Default::default()
        };
        t.change_prefs(|m| m.update_settings(settings)).unwrap();
        let expected = Preferences {
            play_sound: true,
            skipped_update_version: Some("9.9.9".into()),
            ..Default::default()
        };
        assert_eq!(t.prefs_on_disk(), expected);

        t.change_prefs(|m| m.reset_to_defaults()).unwrap();
        assert_eq!(t.prefs_on_disk(), Preferences::default());
    }

    #[test]
    fn test_preferences_are_unchanged_when_the_engine_rejects_them() {
        let (t, _) = sample_app();
        let original = Preferences {
            play_sound: true,
            ..Default::default()
        };
        t.set_prefs(original.clone());
        t.engine.engine.lock().unwrap().break_for_testing();

        let error = t.change_prefs(|m| m.update(Preferences::default()));

        assert_eq!(error.unwrap_err().code, "ENGINE_ERROR");
        assert_eq!(t.prefs.read(|m| m.get().clone()).unwrap(), original);
        assert_eq!(t.prefs_on_disk(), original);
    }

    #[test]
    fn test_a_panic_during_a_change_does_not_block_later_ones() {
        use std::panic::{catch_unwind, AssertUnwindSafe};
        let (t, ids) = sample_app();
        let panicked = catch_unwind(AssertUnwindSafe(|| {
            t.change(|_| -> Result<(), ComboManagerError> { panic!("on purpose") })
        }));
        assert!(panicked.is_err());
        let panicked = catch_unwind(AssertUnwindSafe(|| {
            // This one also holds the engine mutex.
            t.change_prefs(|_| -> Result<(), PreferencesError> { panic!("on purpose") })
        }));
        assert!(panicked.is_err());

        assert_eq!(t.keywords(), ["sig", "off", "job", "old"]);
        t.change(|m| m.delete_combo(ids.sig)).unwrap();
        t.change_prefs(|m| m.add_excluded_app("keepass".into()))
            .unwrap();
        assert_eq!(expanding(&t), ["job"]);
    }

    #[test]
    fn test_invalid_preferences_do_not_reach_the_engine() {
        let (t, _) = sample_app();
        let invalid = Preferences {
            enabled: false,
            max_backups: 0,
            ..Default::default()
        };
        let error = t.change_prefs(|m| m.update(invalid));
        assert_eq!(error.unwrap_err().code, "VALIDATION_ERROR");
        assert_eq!(expanding(&t), ["sig", "job"]);
    }

    /// The order in the module comment: whoever waits for the engine must not
    /// hold a manager.
    #[test]
    fn test_managers_are_available_while_a_change_waits_for_the_engine() {
        let (t, ids) = sample_app();
        let engine: std::sync::MutexGuard<'_, EngineManager> = t.engine.engine.lock().unwrap();
        std::thread::scope(|scope| {
            let change = scope.spawn(|| t.change(|m| m.delete_combo(ids.sig)));
            let prefs = scope.spawn(|| t.change_prefs(|m| m.reset_to_defaults()));
            // The change is visible as soon as it is saved, although the engine
            // does not have it yet.
            let start = std::time::Instant::now();
            while t.keywords() != ["off", "job", "old"] {
                assert!(start.elapsed().as_secs() < 30, "the change is not saved");
                std::thread::yield_now();
            }
            assert!(!change.is_finished() && !prefs.is_finished());
            assert!(t.prefs.read(|m| m.get().enabled).unwrap());
            drop(engine);
        });
        assert_eq!(expanding(&t), ["job"]);
    }
}
