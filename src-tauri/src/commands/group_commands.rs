//! Tauri IPC commands for group CRUD operations.

use tauri::{AppHandle, State};
use uuid::Uuid;

use crate::models::group::Group;

use super::combo_commands::parse_uuids;
use super::data_commands::change_library;
use super::error::CommandError;
use super::AppState;

/// Parses a UUID string, returning a `CommandError` on failure.
fn parse_uuid(field: &str, value: &str) -> Result<Uuid, CommandError> {
    Uuid::parse_str(value).map_err(|_| CommandError::invalid_uuid(field, value))
}

/// Returns all groups.
#[tauri::command]
pub fn get_all_groups(state: State<AppState>) -> Result<Vec<Group>, CommandError> {
    state.read(|manager| manager.get_all_groups())
}

/// Returns a single group by ID.
#[tauri::command]
pub fn get_group(state: State<AppState>, id: String) -> Result<Option<Group>, CommandError> {
    let uuid = parse_uuid("id", &id)?;
    state.read(|manager| manager.get_group(uuid))
}

/// Creates a new group.
#[tauri::command]
pub fn create_group(
    app: AppHandle,
    name: String,
    description: String,
    enabled: bool,
) -> Result<Group, CommandError> {
    change_library(&app, |manager| {
        manager.create_group(name, description, enabled)
    })
}

/// Updates an existing group. Only provided fields are changed.
#[tauri::command]
pub fn update_group(
    app: AppHandle,
    id: String,
    name: Option<String>,
    description: Option<String>,
    enabled: Option<bool>,
) -> Result<Group, CommandError> {
    let uuid = parse_uuid("id", &id)?;
    change_library(&app, |manager| {
        manager.update_group(uuid, name, description, enabled)
    })
}

/// Deletes a group and moves its combos to the default group.
#[tauri::command]
pub fn delete_group(app: AppHandle, id: String) -> Result<(), CommandError> {
    let uuid = parse_uuid("id", &id)?;
    change_library(&app, |manager| manager.delete_group(uuid))
}

/// Toggles a group's enabled state and returns the new state. The combos in the
/// group keep their own state.
#[tauri::command]
pub fn toggle_group(app: AppHandle, id: String) -> Result<bool, CommandError> {
    let uuid = parse_uuid("id", &id)?;
    change_library(&app, |manager| manager.toggle_group(uuid))
}

/// Puts the groups into the order of `ids`, which has to contain all of them.
#[tauri::command]
pub fn reorder_groups(app: AppHandle, ids: Vec<String>) -> Result<(), CommandError> {
    let ids = parse_uuids("ids", &ids)?;
    change_library(&app, |manager| manager.reorder_groups(&ids))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_uuid_valid() {
        let id = Uuid::new_v4();
        assert!(parse_uuid("id", &id.to_string()).is_ok());
    }

    #[test]
    fn test_parse_uuid_invalid() {
        assert!(parse_uuid("id", "bad").is_err());
    }
}
