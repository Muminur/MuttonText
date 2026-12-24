//! Tauri IPC commands for combo CRUD operations.

use tauri::{AppHandle, State};
use uuid::Uuid;

use crate::models::combo::{keyword_can_trigger, validate_keyword, Combo};
use crate::models::matching::MatchingMode;

use super::data_commands::change_library;
use super::error::CommandError;
use super::AppState;

/// Parses a UUID string, returning a `CommandError` on failure.
fn parse_uuid(field: &str, value: &str) -> Result<Uuid, CommandError> {
    Uuid::parse_str(value).map_err(|_| CommandError::invalid_uuid(field, value))
}

/// Parses a matching mode string ("strict" or "loose").
fn parse_matching_mode(value: &str) -> Result<MatchingMode, CommandError> {
    match value.to_lowercase().as_str() {
        "strict" => Ok(MatchingMode::Strict),
        "loose" => Ok(MatchingMode::Loose),
        _ => Err(CommandError::invalid_matching_mode(value)),
    }
}

/// Returns all combos.
#[tauri::command]
pub fn get_all_combos(state: State<AppState>) -> Result<Vec<Combo>, CommandError> {
    state.read(|manager| manager.get_all_combos())
}

/// Returns a single combo by ID, or null if not found.
#[tauri::command]
pub fn get_combo(state: State<AppState>, id: String) -> Result<Option<Combo>, CommandError> {
    let uuid = parse_uuid("id", &id)?;
    state.read(|manager| manager.get_combo(uuid))
}

/// Returns why typing the keyword would never trigger a combo, or null. This is
/// only a warning: such a combo can be saved.
#[tauri::command]
pub fn get_keyword_warning(keyword: String) -> Option<String> {
    keyword_warning(&keyword)
}

fn keyword_warning(keyword: &str) -> Option<String> {
    let keyword = keyword.trim();
    if validate_keyword(keyword).is_err() || keyword_can_trigger(keyword) {
        return None;
    }
    Some(
        "Typing this keyword will not expand it: only the letters a–z and digits are recognised."
            .to_string(),
    )
}

/// Creates a new combo.
#[tauri::command]
#[allow(clippy::too_many_arguments)] // arguments are the frontend IPC contract
pub fn create_combo(
    app: AppHandle,
    name: String,
    keyword: String,
    snippet: String,
    group_id: String,
    matching_mode: String,
    case_sensitive: bool,
) -> Result<Combo, CommandError> {
    let gid = parse_uuid("group_id", &group_id)?;
    let mode = parse_matching_mode(&matching_mode)?;
    change_library(&app, |manager| {
        manager.create_combo(name, keyword, snippet, gid, mode, case_sensitive)
    })
}

/// Updates an existing combo. Only provided fields are changed.
#[tauri::command]
#[allow(clippy::too_many_arguments)] // arguments are the frontend IPC contract
pub fn update_combo(
    app: AppHandle,
    id: String,
    name: Option<String>,
    keyword: Option<String>,
    snippet: Option<String>,
    group_id: Option<String>,
    matching_mode: Option<String>,
    case_sensitive: Option<bool>,
    enabled: Option<bool>,
) -> Result<Combo, CommandError> {
    let uuid = parse_uuid("id", &id)?;
    let gid = group_id.map(|g| parse_uuid("group_id", &g)).transpose()?;
    let mode = matching_mode.map(|m| parse_matching_mode(&m)).transpose()?;
    change_library(&app, |manager| {
        manager.update_combo(
            uuid,
            name,
            keyword,
            snippet,
            gid,
            mode,
            case_sensitive,
            enabled,
        )
    })
}

/// Deletes a combo by ID.
#[tauri::command]
pub fn delete_combo(app: AppHandle, id: String) -> Result<(), CommandError> {
    let uuid = parse_uuid("id", &id)?;
    change_library(&app, |manager| manager.delete_combo(uuid))
}

/// Duplicates a combo, returning the new copy, which is switched off.
#[tauri::command]
pub fn duplicate_combo(app: AppHandle, id: String) -> Result<Combo, CommandError> {
    let uuid = parse_uuid("id", &id)?;
    change_library(&app, |manager| manager.duplicate_combo(uuid))
}

/// Moves a combo to a different group.
#[tauri::command]
pub fn move_combo_to_group(
    app: AppHandle,
    combo_id: String,
    group_id: String,
) -> Result<(), CommandError> {
    let cid = parse_uuid("combo_id", &combo_id)?;
    let gid = parse_uuid("group_id", &group_id)?;
    change_library(&app, |manager| manager.move_combo_to_group(cid, gid))
}

/// Toggles a combo's enabled state and returns the new state.
#[tauri::command]
pub fn toggle_combo(app: AppHandle, id: String) -> Result<bool, CommandError> {
    let uuid = parse_uuid("id", &id)?;
    change_library(&app, |manager| manager.toggle_combo(uuid))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_keyword_warning() {
        for keyword in ["sig", "Sig2", " sig "] {
            assert_eq!(keyword_warning(keyword), None, "{keyword:?}");
        }
        for keyword in [";sig", "e-mail", "été"] {
            let warning = keyword_warning(keyword).unwrap_or_default();
            assert!(warning.contains("letters a–z and digits"), "{keyword:?}");
        }
        // These are errors already.
        for keyword in ["", " ", "x", ";", "a b"] {
            assert_eq!(keyword_warning(keyword), None, "{keyword:?}");
        }
    }

    #[test]
    fn test_parse_uuid_valid() {
        let id = Uuid::new_v4();
        let result = parse_uuid("id", &id.to_string());
        assert!(result.is_ok());
        assert_eq!(result.unwrap(), id);
    }

    #[test]
    fn test_parse_uuid_invalid() {
        let result = parse_uuid("id", "not-a-uuid");
        assert!(result.is_err());
    }

    #[test]
    fn test_parse_matching_mode_strict() {
        assert_eq!(parse_matching_mode("strict").unwrap(), MatchingMode::Strict);
        assert_eq!(parse_matching_mode("Strict").unwrap(), MatchingMode::Strict);
        assert_eq!(parse_matching_mode("STRICT").unwrap(), MatchingMode::Strict);
    }

    #[test]
    fn test_parse_matching_mode_loose() {
        assert_eq!(parse_matching_mode("loose").unwrap(), MatchingMode::Loose);
    }

    #[test]
    fn test_parse_matching_mode_invalid() {
        let result = parse_matching_mode("invalid");
        assert!(result.is_err());
    }
}
