//! Tauri IPC commands for import, export, backup, and update operations.

use std::sync::Mutex;

use chrono::Utc;
use tauri::{AppHandle, Manager};

use crate::commands::error::CommandError;
use crate::managers::backup_manager::{BackupInfo, BackupManager};
use crate::managers::combo_manager::{ComboManager, ComboManagerError};
use crate::managers::export_manager::{write_export, ExportFormat, ExportManager};
use crate::managers::import_manager::{
    ConflictResolution, ImportFormat, ImportManager, ImportPreview, ImportResult, ParsedImport,
};
use crate::managers::update_manager::{UpdateManager, UpdateStatus, VersionInfo};
use crate::models::combo::Combo;
use crate::models::group::Group;
use crate::models::preferences::Preferences;

use super::engine_commands::EngineState;
use super::preferences_commands::sync_autostart;
use super::state::{lock, AppState, PreferencesState};

/// State for backup manager, managed by Tauri.
pub struct BackupState {
    pub backup_manager: Mutex<BackupManager>,
}

/// State for update manager, managed by Tauri.
pub struct UpdateState {
    pub update_manager: Mutex<UpdateManager>,
}

impl From<crate::managers::import_manager::ImportError> for CommandError {
    fn from(err: crate::managers::import_manager::ImportError) -> Self {
        CommandError {
            code: "IMPORT_ERROR".to_string(),
            message: err.to_string(),
        }
    }
}

impl From<crate::managers::export_manager::ExportError> for CommandError {
    fn from(err: crate::managers::export_manager::ExportError) -> Self {
        CommandError {
            code: "EXPORT_ERROR".to_string(),
            message: err.to_string(),
        }
    }
}

// From<BackupError> for CommandError is now in error.rs (MT-1106)

fn parse_import_format(format: &str) -> Result<ImportFormat, CommandError> {
    match format {
        "beeftextJson" => Ok(ImportFormat::BeeftextJson),
        "beeftextCsv" => Ok(ImportFormat::BeeftextCsv),
        "textExpanderCsv" => Ok(ImportFormat::TextExpanderCsv),
        "muttonTextJson" => Ok(ImportFormat::MuttonTextJson),
        _ => Err(CommandError {
            code: "INVALID_FORMAT".to_string(),
            message: format!("Unknown import format: {}", format),
        }),
    }
}

fn parse_conflict_resolution(resolution: &str) -> Result<ConflictResolution, CommandError> {
    match resolution {
        "skip" => Ok(ConflictResolution::Skip),
        "overwrite" => Ok(ConflictResolution::Overwrite),
        "rename" => Ok(ConflictResolution::Rename),
        _ => Err(CommandError {
            code: "INVALID_CONFLICT_RESOLUTION".to_string(),
            message: format!("Unknown conflict resolution: {}", resolution),
        }),
    }
}

fn parse_export_format(format: &str) -> Result<ExportFormat, CommandError> {
    match format {
        "muttonTextJson" => Ok(ExportFormat::MuttonTextJson),
        "textExpanderCsv" => Ok(ExportFormat::TextExpanderCsv),
        "cheatsheetCsv" => Ok(ExportFormat::CheatsheetCsv),
        _ => Err(CommandError {
            code: "INVALID_FORMAT".to_string(),
            message: format!("Unknown export format: {}", format),
        }),
    }
}

/// What a restore did, for display.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreResult {
    pub combo_count: usize,
    pub group_count: usize,
    /// `false` if the backup has no preferences or they could not be applied.
    pub preferences_restored: bool,
    /// Problems that did not stop the restore.
    pub warnings: Vec<String>,
}

/// Carries out a command that changes the library: saves the change, updates the
/// engine and creates an automatic backup if one is due.
pub(super) fn change_library<T>(
    app: &AppHandle,
    change: impl FnOnce(&mut ComboManager) -> Result<T, ComboManagerError>,
) -> Result<T, CommandError> {
    let result = app
        .state::<AppState>()
        .change(&app.state::<EngineState>(), change)?;
    auto_backup(app);
    Ok(result)
}

/// Merges parsed combos into the library and reloads the engine.
fn import_into_library(
    app: &AppState,
    engine: &EngineState,
    parsed: ParsedImport,
    conflict: ConflictResolution,
) -> Result<ImportResult, CommandError> {
    let (mut result, engine_updated) =
        app.change_and_report(engine, |manager| manager.import(parsed, conflict))?;
    // The combos are saved at this point, so this is not a failed import.
    if let Err(e) = engine_updated {
        result.errors.push(e.message);
    }
    Ok(result)
}

/// Copies the state that belongs into a backup, one lock at a time.
fn current_state(
    app: &AppState,
    prefs: &PreferencesState,
) -> Result<(Vec<Combo>, Vec<Group>, Preferences), CommandError> {
    let (combos, groups) =
        app.read(|manager| (manager.get_all_combos(), manager.get_all_groups()))?;
    let preferences = prefs.read(|manager| manager.get().clone())?;
    Ok((combos, groups, preferences))
}

fn back_up_now(
    app: &AppState,
    prefs: &PreferencesState,
    backup: &BackupState,
) -> Result<BackupInfo, CommandError> {
    let (combos, groups, preferences) = current_state(app, prefs)?;
    let manager = lock(&backup.backup_manager);
    Ok(manager.back_up_and_prune(&combos, &groups, &preferences, None)?)
}

/// Replaces the library, and the preferences if the backup has any, after
/// backing up the current state.
fn restore_into_library(
    app: &AppState,
    prefs: &PreferencesState,
    engine: &EngineState,
    backup: &BackupState,
    backup_id: &str,
) -> Result<RestoreResult, CommandError> {
    let (combos, groups, preferences) = current_state(app, prefs)?;
    let data = {
        let manager = lock(&backup.backup_manager);
        let data = manager.restore_backup(backup_id)?;
        // Nothing is replaced unless this works.
        manager.back_up_and_prune(&combos, &groups, &preferences, Some(backup_id))?;
        data
    };

    let mut warnings = Vec::new();
    let restored_preferences = data.preferences().map_err(CommandError::from);

    let (switched_off, engine_updated) = app.change_and_report(engine, |manager| {
        manager.replace_library(data.groups, data.combos)
    })?;
    if switched_off > 0 {
        warnings.push(format!(
            "{switched_off} combo(s) with an invalid keyword or snippet were restored switched off"
        ));
    }
    if let Err(e) = engine_updated {
        warnings.push(e.message);
    }
    let (combo_count, group_count) = app.read(|manager| {
        (
            manager.get_all_combos().len(),
            manager.get_all_groups().len(),
        )
    })?;

    let applied = restored_preferences.and_then(|preferences| {
        let Some(preferences) = preferences else {
            return Ok(false);
        };
        prefs.change(engine, |manager| manager.update(preferences))?;
        Ok(true)
    });
    let preferences_restored = applied.unwrap_or_else(|e| {
        warnings.push(format!("The preferences were not restored: {}", e.message));
        false
    });

    Ok(RestoreResult {
        combo_count,
        group_count,
        preferences_restored,
        warnings,
    })
}

fn run_auto_backup(
    app: &AppState,
    prefs: &PreferencesState,
    backup: &BackupState,
) -> Result<Option<BackupInfo>, CommandError> {
    let (combos, groups, preferences) = current_state(app, prefs)?;
    let manager = lock(&backup.backup_manager);
    Ok(manager.auto_backup_if_due(&combos, &groups, &preferences, Utc::now())?)
}

/// Creates an automatic backup if one is due. Call this at startup and after
/// saving a change to the library. A failure is only logged, because the
/// change itself has been saved.
pub fn auto_backup(app: &AppHandle) {
    match run_auto_backup(
        &app.state::<AppState>(),
        &app.state::<PreferencesState>(),
        &app.state::<BackupState>(),
    ) {
        Ok(Some(info)) => tracing::info!("Created automatic backup {}", info.id),
        Ok(None) => {}
        Err(e) => tracing::warn!("Automatic backup failed: {}", e),
    }
}

fn parse_import(content: &str, format: &str) -> Result<ParsedImport, CommandError> {
    const MAX_IMPORT_SIZE: usize = 10 * 1024 * 1024; // 10 MB
    if content.len() > MAX_IMPORT_SIZE {
        return Err(CommandError {
            code: "VALIDATION_ERROR".to_string(),
            message: "Import content exceeds 10 MB limit".to_string(),
        });
    }

    let fmt = if format == "auto" {
        ImportManager::detect_format(content)?
    } else {
        parse_import_format(format)?
    };

    match fmt {
        ImportFormat::BeeftextJson => Ok(ImportManager::import_beeftext_json(content)?),
        ImportFormat::BeeftextCsv => Ok(ImportManager::import_beeftext_csv(content)?),
        ImportFormat::TextExpanderCsv => Ok(ImportManager::import_textexpander_csv(content)?),
        ImportFormat::MuttonTextJson => Ok(ImportManager::import_muttontext_json(content)?),
    }
}

/// Import combos from the given content string into the library.
#[tauri::command]
pub fn import_combos(
    content: String,
    format: String,
    conflict_resolution: String,
    app: AppHandle,
    state: tauri::State<'_, AppState>,
    engine_state: tauri::State<'_, EngineState>,
) -> Result<ImportResult, CommandError> {
    let conflict = parse_conflict_resolution(&conflict_resolution)?;
    let parsed = parse_import(&content, &format)?;
    let result = import_into_library(&state, &engine_state, parsed, conflict)?;
    auto_backup(&app);
    Ok(result)
}

/// Preview what an import would produce.
#[tauri::command]
pub fn preview_import(content: String) -> Result<ImportPreview, CommandError> {
    const MAX_IMPORT_SIZE: usize = 10 * 1024 * 1024; // 10 MB
    if content.len() > MAX_IMPORT_SIZE {
        return Err(CommandError {
            code: "VALIDATION_ERROR".to_string(),
            message: "Import content exceeds 10 MB limit".to_string(),
        });
    }

    Ok(ImportManager::preview_import(&content)?)
}

/// Export combos to the given format.
#[tauri::command]
pub fn export_combos(
    format: String,
    state: tauri::State<'_, AppState>,
) -> Result<String, CommandError> {
    let fmt = parse_export_format(&format)?;
    let (combos, groups) =
        state.read(|manager| (manager.get_all_combos(), manager.get_all_groups()))?;
    Ok(ExportManager::export_to_format(&combos, &groups, fmt)?)
}

/// Writes an export into the user's downloads folder and returns the path of the
/// new file.
#[tauri::command]
pub fn export_combos_to_file(
    format: String,
    state: tauri::State<'_, AppState>,
) -> Result<String, CommandError> {
    let file_format = parse_export_format(&format)?;
    let content = export_combos(format, state)?;
    // Not every Linux desktop has a downloads folder.
    let downloads = dirs::download_dir().filter(|dir| dir.is_dir());
    let error = |message: String| CommandError {
        code: "EXPORT_ERROR".to_string(),
        message,
    };
    let dir = downloads
        .or_else(dirs::home_dir)
        .ok_or_else(|| error("There is no folder to write the export to".to_string()))?;
    let path = write_export(&dir, file_format, &content).map_err(|e| {
        error(format!(
            "The export could not be written to {}: {e}",
            dir.display()
        ))
    })?;
    Ok(path.display().to_string())
}

/// Create a new backup.
#[tauri::command]
pub fn create_backup(
    state: tauri::State<'_, AppState>,
    prefs_state: tauri::State<'_, PreferencesState>,
    backup_state: tauri::State<'_, BackupState>,
) -> Result<BackupInfo, CommandError> {
    back_up_now(&state, &prefs_state, &backup_state)
}

/// Restore a backup by ID, replacing the current library and preferences.
#[tauri::command]
pub fn restore_backup(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
    prefs_state: tauri::State<'_, PreferencesState>,
    engine_state: tauri::State<'_, EngineState>,
    backup_state: tauri::State<'_, BackupState>,
    backup_id: String,
) -> Result<RestoreResult, CommandError> {
    let result = restore_into_library(
        &state,
        &prefs_state,
        &engine_state,
        &backup_state,
        &backup_id,
    )?;
    if result.preferences_restored {
        sync_autostart(&app, &prefs_state.read(|manager| manager.get().clone())?);
    }
    Ok(result)
}

/// List all available backups.
#[tauri::command]
pub fn list_backups(
    backup_state: tauri::State<'_, BackupState>,
) -> Result<Vec<BackupInfo>, CommandError> {
    Ok(lock(&backup_state.backup_manager).list_backups()?)
}

/// Delete a backup by ID.
#[tauri::command]
pub fn delete_backup(
    backup_state: tauri::State<'_, BackupState>,
    backup_id: String,
) -> Result<(), CommandError> {
    Ok(lock(&backup_state.backup_manager).delete_backup(&backup_id)?)
}

/// Tells whether the latest release is newer than this version.
#[tauri::command]
pub fn check_for_updates(
    update_state: tauri::State<'_, UpdateState>,
    prefs_state: tauri::State<'_, PreferencesState>,
    latest: VersionInfo,
) -> Result<UpdateStatus, CommandError> {
    let skipped = prefs_state.read(|manager| manager.get().skipped_update_version.clone())?;
    let manager = lock(&update_state.update_manager);
    Ok(manager.check(&latest.version, skipped.as_deref()))
}

/// Skips a version: it is not reported any more, also after a restart.
#[tauri::command]
pub fn skip_update_version(
    prefs_state: tauri::State<'_, PreferencesState>,
    engine_state: tauri::State<'_, EngineState>,
    version: String,
) -> Result<(), CommandError> {
    prefs_state.change(&engine_state, |manager| {
        manager.skip_update_version(version)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    // ── Format Parsing ───────────────────────────────────────────

    #[test]
    fn test_parse_import_format_valid() {
        assert_eq!(
            parse_import_format("beeftextJson").unwrap(),
            ImportFormat::BeeftextJson
        );
        assert_eq!(
            parse_import_format("beeftextCsv").unwrap(),
            ImportFormat::BeeftextCsv
        );
        assert_eq!(
            parse_import_format("textExpanderCsv").unwrap(),
            ImportFormat::TextExpanderCsv
        );
        assert_eq!(
            parse_import_format("muttonTextJson").unwrap(),
            ImportFormat::MuttonTextJson
        );
    }

    #[test]
    fn test_parse_import_format_invalid() {
        assert!(parse_import_format("badFormat").is_err());
    }

    #[test]
    fn test_parse_conflict_resolution_valid() {
        assert_eq!(
            parse_conflict_resolution("skip").unwrap(),
            ConflictResolution::Skip
        );
        assert_eq!(
            parse_conflict_resolution("overwrite").unwrap(),
            ConflictResolution::Overwrite
        );
        assert_eq!(
            parse_conflict_resolution("rename").unwrap(),
            ConflictResolution::Rename
        );
    }

    #[test]
    fn test_parse_conflict_resolution_invalid() {
        assert!(parse_conflict_resolution("bad").is_err());
    }

    #[test]
    fn test_parse_export_format_valid() {
        assert_eq!(
            parse_export_format("muttonTextJson").unwrap(),
            ExportFormat::MuttonTextJson
        );
        assert_eq!(
            parse_export_format("textExpanderCsv").unwrap(),
            ExportFormat::TextExpanderCsv
        );
        assert_eq!(
            parse_export_format("cheatsheetCsv").unwrap(),
            ExportFormat::CheatsheetCsv
        );
    }

    #[test]
    fn test_parse_export_format_invalid() {
        assert!(parse_export_format("bad").is_err());
    }

    // ── ImportResult Serialization ───────────────────────────────

    #[test]
    fn test_import_result_serialization() {
        let result = ImportResult {
            imported_count: 5,
            skipped_count: 1,
            errors: vec!["test error".to_string()],
        };
        let json = serde_json::to_string(&result).unwrap();
        assert!(json.contains("importedCount"));
        assert!(json.contains("skippedCount"));
    }

    #[test]
    fn test_restore_result_serialization_matches_the_frontend_type() {
        let result = RestoreResult {
            combo_count: 2,
            group_count: 1,
            preferences_restored: true,
            warnings: vec!["note".to_string()],
        };
        assert_eq!(
            serde_json::to_value(&result).unwrap(),
            serde_json::json!({
                "comboCount": 2,
                "groupCount": 1,
                "preferencesRestored": true,
                "warnings": ["note"],
            })
        );
    }

    // ── ExportFormat Serialization ───────────────────────────────

    #[test]
    fn test_export_format_serialization() {
        let json = serde_json::to_string(&ExportFormat::MuttonTextJson).unwrap();
        assert_eq!(json, r#""muttonTextJson""#);
    }

    // ── ImportFormat Serialization ───────────────────────────────

    #[test]
    fn test_import_format_serialization() {
        let json = serde_json::to_string(&ImportFormat::BeeftextJson).unwrap();
        assert_eq!(json, r#""beeftextJson""#);
    }

    // ── Command Error From conversions ───────────────────────────

    #[test]
    fn test_import_error_to_command_error() {
        let err: CommandError =
            crate::managers::import_manager::ImportError::UnrecognizedFormat.into();
        assert_eq!(err.code, "IMPORT_ERROR");
    }

    #[test]
    fn test_export_error_to_command_error() {
        let err: CommandError =
            crate::managers::export_manager::ExportError::Serialization("test".to_string()).into();
        assert_eq!(err.code, "EXPORT_ERROR");
    }

    #[test]
    fn test_backup_error_to_command_error() {
        let err: CommandError =
            crate::managers::backup_manager::BackupError::NotFound("test".to_string()).into();
        assert_eq!(err.code, "BACKUP_NOT_FOUND");
    }

    // ── Import/Export commands (no Tauri state) ──────────────────

    #[test]
    fn test_parse_import_with_explicit_format() {
        let content = r#"{"combos":[{"keyword":"sig","snippet":"hello"}],"groups":[]}"#;
        let parsed = parse_import(content, "beeftextJson").unwrap();
        assert_eq!(parsed.combos.len(), 1);
    }

    #[test]
    fn test_parse_import_auto_detects_format() {
        let content = r#"{"combos":[{"keyword":"sig","snippet":"hello"}],"groups":[]}"#;
        let parsed = parse_import(content, "auto").unwrap();
        assert_eq!(parsed.combos.len(), 1);
    }

    #[test]
    fn test_preview_import_command() {
        let content = r#"{"combos":[{"keyword":"sig","snippet":"hello"}],"groups":[{"name":"G"}]}"#;
        let preview = preview_import(content.to_string()).unwrap();
        assert_eq!(preview.combo_count, 1);
    }

    #[test]
    fn test_export_combos_logic() {
        use crate::models::combo::ComboBuilder;

        let group = Group::new("Test");
        let combo = ComboBuilder::new()
            .keyword("sig")
            .snippet("hello")
            .group_id(group.id)
            .build()
            .unwrap();
        let fmt = parse_export_format("muttonTextJson").unwrap();
        let result = ExportManager::export_to_format(&[combo], &[group], fmt).unwrap();
        assert!(result.contains("sig"));
    }

    #[test]
    fn test_export_format_parsing() {
        assert!(parse_export_format("muttonTextJson").is_ok());
        assert!(parse_export_format("textExpanderCsv").is_ok());
        assert!(parse_export_format("cheatsheetCsv").is_ok());
        assert!(parse_export_format("invalidFormat").is_err());
    }

    // ── Import Size Limit ────────────────────────────────────────

    #[test]
    fn test_parse_import_size_limit() {
        let huge_content = "x".repeat(11 * 1024 * 1024); // 11 MB - exceeds 10 MB limit
        let result = parse_import(&huge_content, "muttonTextJson");
        assert!(result.is_err());
        let err = result.unwrap_err();
        assert_eq!(err.code, "VALIDATION_ERROR");
        assert!(err.message.contains("10 MB limit"));
    }

    #[test]
    fn test_preview_import_size_limit() {
        let huge_content = "x".repeat(11 * 1024 * 1024); // 11 MB - exceeds 10 MB limit
        let result = preview_import(huge_content);
        assert!(result.is_err());
        let err = result.unwrap_err();
        assert_eq!(err.code, "VALIDATION_ERROR");
        assert!(err.message.contains("10 MB limit"));
    }

    #[test]
    fn test_parse_import_within_size_limit() {
        let content = r#"{"combos":[],"groups":[]}"#;
        // This is well within the 10 MB limit
        assert!(parse_import(content, "muttonTextJson").is_ok());
    }

    // ── Commands that change the library ─────────────────────────

    use super::super::test_app::TestApp;

    impl TestApp {
        fn backups(&self) -> Vec<BackupInfo> {
            let mgr = self.backup.backup_manager.lock().unwrap();
            mgr.list_backups().unwrap()
        }

        fn back_up(&self) -> BackupInfo {
            back_up_now(&self.app, &self.prefs, &self.backup).unwrap()
        }

        fn restore(&self, id: &str) -> Result<RestoreResult, CommandError> {
            restore_into_library(&self.app, &self.prefs, &self.engine, &self.backup, id)
        }

        fn library(&self) -> (Vec<Combo>, Vec<Group>) {
            let read = |m: &ComboManager| (m.get_all_combos(), m.get_all_groups());
            self.app.read(read).unwrap()
        }
    }

    #[test]
    fn test_import_reaches_library_disk_and_engine() {
        let t = TestApp::new();
        t.add_combo("sig", "old");
        let content = "Abbreviation,Content,Label\nsig,new,Sig\naddr,street,Addr";
        let parsed = parse_import(content, "textExpanderCsv").unwrap();

        let result =
            import_into_library(&t.app, &t.engine, parsed, ConflictResolution::Overwrite).unwrap();

        assert_eq!((result.imported_count, result.skipped_count), (2, 0));
        assert_eq!(t.keywords(), ["sig", "addr"]);
        assert_eq!(t.keywords_on_disk(), ["sig", "addr"]);
        assert_eq!(t.expand("addr", None).as_deref(), Some("street"));
        assert_eq!(t.expand("sig", None).as_deref(), Some("new"));
    }

    #[test]
    fn test_muttontext_json_import_honours_the_conflict_option() {
        let source = TestApp::new();
        source.add_combo("sig", "new");
        let (combos, groups) = source.library();
        let json = ExportManager::export_muttontext_json(&combos, &groups).unwrap();

        for (option, keywords, sig) in [
            ("skip", vec!["sig"], "old"),
            ("overwrite", vec!["sig"], "new"),
            ("rename", vec!["sig", "sig2"], "old"),
        ] {
            let t = TestApp::new();
            t.add_combo("sig", "old");
            let parsed = parse_import(&json, "auto").unwrap();
            let conflict = parse_conflict_resolution(option).unwrap();
            import_into_library(&t.app, &t.engine, parsed, conflict).unwrap();
            assert_eq!(t.keywords(), keywords, "{option}");
            assert_eq!(t.expand("sig", None).as_deref(), Some(sig), "{option}");
            let renamed = (option == "rename").then_some("new");
            assert_eq!(t.expand("sig2", None).as_deref(), renamed, "{option}");
        }
    }

    #[test]
    fn test_import_of_disabled_groups() {
        // Version 0.6.3 switched the combos off together with their group. Only
        // the format version in the file tells its exports from newer ones.
        let mut old: serde_json::Value =
            serde_json::from_str(include_str!("../../tests/fixtures/combos-0.6.3.json")).unwrap();
        old.as_object_mut().unwrap().remove("schemaVersion");
        let enabled = |json: &str| -> Vec<bool> {
            let t = TestApp::new();
            let parsed = parse_import(json, "auto").unwrap();
            import_into_library(&t.app, &t.engine, parsed, ConflictResolution::Skip).unwrap();
            t.library().0.iter().map(|c| c.enabled).collect()
        };
        assert_eq!(enabled(&old.to_string()), [true, false, true, true]);

        let t = TestApp::new();
        let off = t.add_combo("off", "text");
        t.change(|m| m.toggle_combo(off.id)).unwrap();
        t.change(|m| {
            let work = m.create_group("Work".into(), "".into(), true)?.id;
            m.move_combo_to_group(off.id, work)?;
            m.toggle_group(work)
        })
        .unwrap();
        let (combos, groups) = t.library();
        let export = ExportManager::export_muttontext_json(&combos, &groups).unwrap();
        assert_eq!(enabled(&export), [false]);
        // A backup file is accepted as well and has its version in the metadata.
        let backup = std::fs::read_to_string(t.back_up().path).unwrap();
        assert_eq!(enabled(&backup), [false]);
    }

    #[test]
    fn test_backup_contains_preferences_and_obeys_max_backups() {
        let t = TestApp::new();
        t.add_combo("sig", "text");
        let prefs = Preferences {
            max_backups: 2,
            excluded_apps: vec!["keepassxc".into()],
            ..Default::default()
        };
        t.set_prefs(prefs.clone());
        for _ in 0..4 {
            t.back_up();
        }

        let backups = t.backups();
        assert_eq!(backups.len(), 2);
        let mgr = t.backup.backup_manager.lock().unwrap();
        let data = mgr.restore_backup(&backups[0].id).unwrap();
        assert_eq!(data.preferences().unwrap(), Some(prefs));
    }

    #[test]
    fn test_restore_replaces_library_and_preferences_everywhere() {
        let t = TestApp::new();
        t.add_combo("aa", "first");
        t.set_prefs(Preferences {
            excluded_apps: vec!["keepassxc".into()],
            ..Default::default()
        });
        let backup = t.back_up();
        let id = t.library().0[0].id;
        t.change(|m| m.delete_combo(id)).unwrap();
        t.add_combo("bb", "second");
        t.set_prefs(Preferences::default());

        let result = t.restore(&backup.id).unwrap();

        assert_eq!((result.combo_count, result.group_count), (1, 1));
        assert!(result.preferences_restored);
        assert_eq!(result.warnings, Vec::<String>::new());
        assert_eq!(t.keywords(), ["aa"]);
        assert_eq!(t.keywords_on_disk(), ["aa"]);
        assert_eq!(t.prefs_on_disk().excluded_apps, ["keepassxc"]);
        assert_eq!(t.expand("aa", None).as_deref(), Some("first"));
        assert_eq!(t.expand("aa", Some("KeePassXC")), None);
        assert_eq!(t.expand("bb", None), None);
    }

    #[test]
    fn test_restore_saves_the_current_state_first() {
        let t = TestApp::new();
        t.set_prefs(Preferences {
            max_backups: 1,
            ..Default::default()
        });
        t.add_combo("aa", "first");
        let backup = t.back_up();
        t.add_combo("bb", "second");

        t.restore(&backup.id).unwrap();
        assert_eq!(t.keywords(), ["aa"]);

        // Neither the restored backup nor the safety copy was pruned.
        let backups = t.backups();
        assert_eq!(backups.len(), 2);
        assert_eq!(backups[1].id, backup.id);
        t.restore(&backups[0].id).unwrap();
        assert_eq!(t.keywords(), ["aa", "bb"]);
    }

    #[test]
    fn test_restore_old_backup_without_preferences_keeps_the_current_ones() {
        let t = TestApp::new();
        t.add_combo("aa", "first");
        let backup = {
            let (combos, groups) = t.library();
            let mgr = t.backup.backup_manager.lock().unwrap();
            mgr.create_backup(&combos, &groups, &serde_json::json!({}))
                .unwrap()
        };
        t.add_combo("bb", "second");
        t.set_prefs(Preferences {
            play_sound: true,
            ..Default::default()
        });

        let result = t.restore(&backup.id).unwrap();

        assert_eq!(t.keywords(), ["aa"]);
        assert!(!result.preferences_restored);
        assert_eq!(result.warnings, Vec::<String>::new());
        assert!(t.prefs.read(|m| m.get().play_sound).unwrap());
    }

    #[test]
    fn test_restore_with_unusable_preferences_restores_the_library_and_warns() {
        let t = TestApp::new();
        t.add_combo("aa", "first");
        let combos = t.library().0;
        for prefs in [
            serde_json::json!({ "theme": "plaid" }),
            serde_json::to_value(Preferences {
                max_backups: 0,
                ..Default::default()
            })
            .unwrap(),
        ] {
            let backup = {
                let mgr = t.backup.backup_manager.lock().unwrap();
                mgr.create_backup(&combos, &[], &prefs).unwrap()
            };
            let result = t.restore(&backup.id).unwrap();
            assert_eq!(result.combo_count, 1);
            assert!(!result.preferences_restored);
            assert_eq!(result.warnings.len(), 1);
        }
        let current = t.prefs.read(|m| m.get().clone()).unwrap();
        assert_eq!(current, Preferences::default());
    }

    #[test]
    fn test_restore_of_a_bad_backup_changes_nothing() {
        let t = TestApp::new();
        t.add_combo("aa", "first");
        let backups = t.dir.path().join("backups");
        std::fs::create_dir_all(&backups).unwrap();
        std::fs::write(backups.join("cut.btbackup"), "{ cut").unwrap();

        for (id, code) in [
            ("cut", "BACKUP_INVALID"),
            ("missing", "BACKUP_NOT_FOUND"),
            ("../combos", "BACKUP_INVALID_ID"),
        ] {
            assert_eq!(t.restore(id).unwrap_err().code, code);
        }
        assert_eq!(t.keywords(), ["aa"]);
        assert_eq!(t.backups().len(), 1);
    }

    #[test]
    fn test_auto_backup_runs_only_when_due() {
        let t = TestApp::new();
        let run = || run_auto_backup(&t.app, &t.prefs, &t.backup).unwrap();
        assert!(run().is_none(), "nothing to back up yet");
        t.add_combo("aa", "first");
        assert!(run().is_some());
        assert!(run().is_none(), "the last one is recent");
        assert_eq!(t.backups().len(), 1);

        let off = TestApp::new();
        off.add_combo("aa", "first");
        off.set_prefs(Preferences {
            backup_enabled: false,
            ..Default::default()
        });
        assert!(run_auto_backup(&off.app, &off.prefs, &off.backup)
            .unwrap()
            .is_none());
    }
}
