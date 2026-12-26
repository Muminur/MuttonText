use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use super::matching::MatchingMode;
use crate::platform::Platform;

/// How substituted text is pasted into the active application.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PasteMethod {
    /// Copy to clipboard and simulate Ctrl+V / Cmd+V.
    Clipboard,
    /// Simulate individual keystrokes to type the snippet.
    SimulateKeystrokes,
    /// Use xdotool type command (Linux only, works in terminals).
    XdotoolType,
}

impl PasteMethod {
    /// What is used unless the user chooses something else. On macOS, every
    /// character can be typed, so there is no need to touch the clipboard.
    pub fn default_on(platform: Platform) -> Self {
        match platform {
            Platform::MacOs => Self::SimulateKeystrokes,
            Platform::Linux | Platform::Other => Self::Clipboard,
        }
    }
}

impl Default for PasteMethod {
    fn default() -> Self {
        Self::default_on(Platform::CURRENT)
    }
}

/// Application color theme.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum Theme {
    /// Follow operating system preference.
    #[default]
    System,
    Light,
    Dark,
}

/// User-facing application preferences persisted as JSON.
///
/// Missing fields get their default, so files of older versions keep loading.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Preferences {
    pub enabled: bool,
    pub play_sound: bool,
    pub show_system_tray: bool,
    pub start_at_login: bool,
    pub start_minimized: bool,
    pub default_matching_mode: MatchingMode,
    pub default_case_sensitive: bool,
    pub combo_trigger_shortcut: String,
    pub picker_shortcut: String,
    pub paste_method: PasteMethod,
    pub theme: Theme,
    pub backup_enabled: bool,
    pub backup_interval_hours: u32,
    pub max_backups: u32,
    pub auto_check_updates: bool,
    pub excluded_apps: Vec<String>,
    /// The release that the user does not want to be told about any more.
    pub skipped_update_version: Option<String>,
}

impl Default for Preferences {
    fn default() -> Self {
        Self::default_on(Platform::CURRENT)
    }
}

impl Preferences {
    /// The preferences of a new user.
    pub fn default_on(platform: Platform) -> Self {
        Self {
            enabled: true,
            play_sound: false,
            show_system_tray: true,
            start_at_login: false,
            start_minimized: false,
            default_matching_mode: MatchingMode::default(),
            default_case_sensitive: false,
            combo_trigger_shortcut: String::new(),
            picker_shortcut: "Ctrl+Shift+Space".to_string(),
            paste_method: PasteMethod::default_on(platform),
            theme: Theme::default(),
            backup_enabled: true,
            backup_interval_hours: 24,
            max_backups: 10,
            auto_check_updates: true,
            excluded_apps: Vec::new(),
            skipped_update_version: None,
        }
    }
}

/// Trims the names, drops empty ones and duplicates that only differ in case.
///
/// An empty entry must never reach the matcher: names are matched by substring,
/// and every application name contains the empty string.
pub fn normalize_excluded_apps(apps: Vec<String>) -> Vec<String> {
    let mut seen = HashSet::new();
    apps.into_iter()
        .map(|app| app.trim().to_string())
        .filter(|app| !app.is_empty() && seen.insert(app.to_lowercase()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    // ── PasteMethod tests ───────────────────────────────────────────

    #[test]
    fn test_default_paste_method_of_every_platform() {
        for (platform, expected) in [
            (Platform::Linux, PasteMethod::Clipboard),
            (Platform::MacOs, PasteMethod::SimulateKeystrokes),
            (Platform::Other, PasteMethod::Clipboard),
        ] {
            assert_eq!(PasteMethod::default_on(platform), expected, "{platform:?}");
            let prefs = Preferences::default_on(platform);
            assert_eq!(prefs.paste_method, expected, "{platform:?}");
        }
        let current = Preferences::default_on(Platform::CURRENT);
        assert_eq!(Preferences::default(), current);
        assert_eq!(PasteMethod::default(), current.paste_method);
    }

    #[test]
    fn test_paste_method_serialization_roundtrip() {
        for method in &[
            PasteMethod::Clipboard,
            PasteMethod::SimulateKeystrokes,
            PasteMethod::XdotoolType,
        ] {
            let json = serde_json::to_string(method).expect("serialize");
            let deserialized: PasteMethod = serde_json::from_str(&json).expect("deserialize");
            assert_eq!(*method, deserialized);
        }
    }

    #[test]
    fn test_paste_method_xdotool_serializes_as_camel_case() {
        let method = PasteMethod::XdotoolType;
        let json = serde_json::to_string(&method).expect("serialize");
        assert_eq!(json, "\"xdotoolType\"");
    }

    // ── Theme tests ─────────────────────────────────────────────────

    #[test]
    fn test_theme_default_is_system() {
        assert_eq!(Theme::default(), Theme::System);
    }

    #[test]
    fn test_theme_serialization_roundtrip() {
        for theme in &[Theme::System, Theme::Light, Theme::Dark] {
            let json = serde_json::to_string(theme).expect("serialize");
            let deserialized: Theme = serde_json::from_str(&json).expect("deserialize");
            assert_eq!(*theme, deserialized);
        }
    }

    // ── Preferences Default tests ───────────────────────────────────

    #[test]
    fn test_preferences_default_enabled() {
        let prefs = Preferences::default();
        assert!(prefs.enabled);
    }

    #[test]
    fn test_preferences_default_play_sound_off() {
        let prefs = Preferences::default();
        assert!(!prefs.play_sound);
    }

    #[test]
    fn test_preferences_default_show_tray() {
        let prefs = Preferences::default();
        assert!(prefs.show_system_tray);
    }

    #[test]
    fn test_preferences_default_no_start_at_login() {
        let prefs = Preferences::default();
        assert!(!prefs.start_at_login);
    }

    #[test]
    fn test_preferences_default_not_minimized() {
        let prefs = Preferences::default();
        assert!(!prefs.start_minimized);
    }

    #[test]
    fn test_preferences_default_strict_matching() {
        let prefs = Preferences::default();
        assert_eq!(prefs.default_matching_mode, MatchingMode::Strict);
    }

    #[test]
    fn test_preferences_default_case_insensitive() {
        let prefs = Preferences::default();
        assert!(!prefs.default_case_sensitive);
    }

    #[test]
    fn test_preferences_default_picker_shortcut() {
        let prefs = Preferences::default();
        assert_eq!(prefs.picker_shortcut, "Ctrl+Shift+Space");
    }

    #[test]
    fn test_preferences_default_theme_system() {
        let prefs = Preferences::default();
        assert_eq!(prefs.theme, Theme::System);
    }

    #[test]
    fn test_preferences_default_backup_enabled() {
        let prefs = Preferences::default();
        assert!(prefs.backup_enabled);
        assert_eq!(prefs.backup_interval_hours, 24);
        assert_eq!(prefs.max_backups, 10);
    }

    #[test]
    fn test_preferences_default_auto_updates() {
        let prefs = Preferences::default();
        assert!(prefs.auto_check_updates);
    }

    #[test]
    fn test_preferences_default_no_excluded_apps() {
        let prefs = Preferences::default();
        assert!(prefs.excluded_apps.is_empty());
    }

    // ── Preferences serialization ───────────────────────────────────

    #[test]
    fn test_preferences_serialization_roundtrip() {
        let prefs = Preferences::default();
        let json = serde_json::to_string(&prefs).expect("serialize");
        let deserialized: Preferences = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(prefs, deserialized);
    }

    #[test]
    fn test_every_preferences_field_may_be_missing() {
        let all = serde_json::to_value(Preferences::default()).unwrap();
        for field in all.as_object().unwrap().keys() {
            let mut json = all.clone();
            json.as_object_mut().unwrap().remove(field);
            let loaded = serde_json::from_value::<Preferences>(json).map_err(|e| e.to_string());
            assert_eq!(loaded, Ok(Preferences::default()), "without {field}");
        }
    }

    #[test]
    fn test_missing_field_does_not_reset_the_others() {
        let json = r#"{ "enabled": false, "excludedApps": ["keepassxc"] }"#;
        let loaded = serde_json::from_str::<Preferences>(json).map_err(|e| e.to_string());
        let expected = Preferences {
            enabled: false,
            excluded_apps: vec!["keepassxc".into()],
            ..Default::default()
        };
        assert_eq!(loaded, Ok(expected));
    }

    #[test]
    fn test_unknown_preferences_field_is_ignored() {
        let mut json = serde_json::to_value(Preferences::default()).unwrap();
        json["fromTheFuture"] = serde_json::json!({ "nested": [1, 2] });
        json["maxBackups"] = 42.into();
        let loaded: Preferences = serde_json::from_value(json).unwrap();
        assert_eq!(loaded.max_backups, 42);
    }

    #[test]
    fn test_normalize_excluded_apps() {
        let apps = [
            "",
            "  ",
            " KeePassXC ",
            "keepassxc",
            "code",
            "\t",
            "Code",
            "gedit",
        ];
        assert_eq!(
            normalize_excluded_apps(apps.map(String::from).to_vec()),
            ["KeePassXC", "code", "gedit"]
        );
    }

    #[test]
    fn test_preferences_json_uses_camel_case() {
        let prefs = Preferences::default();
        let json = serde_json::to_string(&prefs).expect("serialize");
        assert!(json.contains("playSound"));
        assert!(json.contains("showSystemTray"));
        assert!(json.contains("startAtLogin"));
        assert!(json.contains("defaultMatchingMode"));
        assert!(json.contains("pasteMethod"));
        assert!(json.contains("backupIntervalHours"));
        assert!(json.contains("excludedApps"));
        // Must NOT contain snake_case
        assert!(!json.contains("play_sound"));
        assert!(!json.contains("start_at_login"));
    }

    #[test]
    fn test_preferences_with_excluded_apps() {
        let prefs = Preferences {
            excluded_apps: vec!["1password".to_string(), "keepass".to_string()],
            ..Default::default()
        };
        let json = serde_json::to_string(&prefs).expect("serialize");
        let deserialized: Preferences = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(deserialized.excluded_apps.len(), 2);
        assert_eq!(deserialized.excluded_apps[0], "1password");
    }

    #[test]
    fn test_preferences_clone() {
        let prefs = Preferences::default();
        let cloned = prefs.clone();
        assert_eq!(prefs, cloned);
    }
}
