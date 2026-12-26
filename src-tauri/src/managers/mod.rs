// Core business logic managers

pub mod combo_manager;
pub mod combo_storage;
pub mod file_watcher;
pub mod preferences_storage;
pub mod storage;
pub mod versioned_file;

// Re-export commonly used types for convenience
pub use combo_manager::{ComboManager, ComboManagerError};
pub use combo_storage::ComboStorage;
pub use file_watcher::FileWatcher;
pub use preferences_storage::PreferencesStorage;
pub use storage::{
    ensure_dirs_exist, get_backups_dir, get_combos_path, get_config_dir, get_logs_dir,
    get_preferences_path, StorageError,
};

pub mod clipboard_manager;
pub mod expansion_pipeline;
pub mod input_manager;
pub mod matching;
pub mod substitution;

// Re-export Milestone 6 types
pub use clipboard_manager::ClipboardManager;
pub use expansion_pipeline::ExpansionPipeline;
pub use matching::{MatchResult, MatcherEngine};
pub use substitution::SubstitutionEngine;

pub mod variable_evaluator;

// Re-export Milestone 7 types
pub use variable_evaluator::{EvalContext, EvalResult, VariableError, VariableEvaluator};

pub mod shortcut_manager;

// Re-export Milestone 8 types
pub use shortcut_manager::{ShortcutError, ShortcutManager};

pub mod emoji_manager;
pub mod lifecycle_manager;
pub mod preferences_manager;
pub mod tray_manager;

// Re-export Milestone 9 types
pub use emoji_manager::{EmojiEntry, EmojiError, EmojiManager};
pub use lifecycle_manager::{AutostartConfig, LifecycleError, LifecycleManager};
pub use preferences_manager::{PreferencesError, PreferencesManager};
pub use tray_manager::{TrayManager, TrayMenuItem, TrayState as TrayIconState};

// Milestone 10: Import/Export/Backup/Update
pub mod backup_manager;
pub mod export_manager;
pub mod import_manager;
pub mod update_manager;

pub use backup_manager::BackupManager;
pub use export_manager::ExportManager;
pub use import_manager::ImportManager;
pub use update_manager::UpdateManager;

// Milestone 11: Bug fixes and performance
pub mod bug_fixes;

// Engine orchestration
pub mod active_app;
pub mod engine_manager;
pub use engine_manager::{EngineError, EngineManager, EngineStatus};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_managers_module_loads() {
        let status: EngineStatus = engine_manager::EngineStatus::Stopped;
        assert_eq!(status, EngineStatus::Stopped);
    }
}
