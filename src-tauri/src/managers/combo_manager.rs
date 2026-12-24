//! Business logic for managing combos and groups.
//!
//! `ComboManager` wraps a `ComboLibrary` and provides CRUD operations
//! for combos and groups, with persistence via `ComboStorage`.

use std::collections::{HashMap, HashSet};

use chrono::Utc;
use thiserror::Error;
use uuid::Uuid;

use crate::managers::combo_storage::ComboStorage;
use crate::managers::import_manager::{ConflictResolution, ImportResult, ParsedImport};
use crate::managers::storage::StorageError;
use crate::models::combo::{Combo, ComboBuilder, ComboValidationError};
use crate::models::group::Group;
use crate::models::library::ComboLibrary;
use crate::models::matching::MatchingMode;

/// Errors that may occur during combo/group management operations.
#[derive(Debug, Error)]
pub enum ComboManagerError {
    #[error("Combo not found: {0}")]
    ComboNotFound(Uuid),
    #[error("Group not found: {0}")]
    GroupNotFound(Uuid),
    #[error("Validation error: {0}")]
    Validation(#[from] ComboValidationError),
    #[error("{0}")]
    ValidationMessage(String),
    #[error("Storage error: {0}")]
    Storage(#[from] StorageError),
}

/// Manages the in-memory combo library and persists changes to disk.
pub struct ComboManager {
    library: ComboLibrary,
    storage: ComboStorage,
}

impl ComboManager {
    /// Creates a new `ComboManager` by loading the library from the given storage.
    pub fn new(storage: ComboStorage) -> Result<Self, ComboManagerError> {
        let library = storage.load()?;
        let mut mgr = Self { library, storage };
        mgr.ensure_default_group()?;
        Ok(mgr)
    }

    /// Creates a `ComboManager` with the given library and storage (useful for testing).
    pub fn with_library(library: ComboLibrary, storage: ComboStorage) -> Self {
        Self { library, storage }
    }

    // ── Combo operations ────────────────────────────────────────────

    /// Returns all combos.
    pub fn get_all_combos(&self) -> Vec<Combo> {
        self.library.combos.clone()
    }

    /// Returns a combo by ID, or `None` if not found.
    pub fn get_combo(&self, id: Uuid) -> Option<Combo> {
        self.library.combos.iter().find(|c| c.id == id).cloned()
    }

    /// Creates a new combo and persists the library.
    pub fn create_combo(
        &mut self,
        name: String,
        keyword: String,
        snippet: String,
        group_id: Uuid,
        matching_mode: MatchingMode,
        case_sensitive: bool,
    ) -> Result<Combo, ComboManagerError> {
        if !self.library.groups.iter().any(|g| g.id == group_id) {
            return Err(ComboManagerError::GroupNotFound(group_id));
        }

        let combo = ComboBuilder::new()
            .name(name)
            .keyword(keyword)
            .snippet(snippet)
            .group_id(group_id)
            .matching_mode(matching_mode)
            .case_sensitive(case_sensitive)
            .build()?;

        self.library.add_combo(combo.clone());
        self.persist()?;
        Ok(combo)
    }

    /// Updates an existing combo. Only provided fields are changed.
    #[allow(clippy::too_many_arguments)] // one optional argument per updatable field; callers rely on it
    pub fn update_combo(
        &mut self,
        id: Uuid,
        name: Option<String>,
        keyword: Option<String>,
        snippet: Option<String>,
        group_id: Option<Uuid>,
        matching_mode: Option<MatchingMode>,
        case_sensitive: Option<bool>,
        enabled: Option<bool>,
    ) -> Result<Combo, ComboManagerError> {
        // Check group exists before mutating
        if let Some(gid) = group_id {
            if !self.library.groups.iter().any(|g| g.id == gid) {
                return Err(ComboManagerError::GroupNotFound(gid));
            }
        }

        let combo = self
            .library
            .combos
            .iter_mut()
            .find(|c| c.id == id)
            .ok_or(ComboManagerError::ComboNotFound(id))?;

        if let Some(name) = name {
            combo.name = name;
        }
        if let Some(keyword) = keyword {
            combo.keyword = keyword;
        }
        if let Some(snippet) = snippet {
            combo.snippet = snippet;
        }
        if let Some(gid) = group_id {
            combo.group_id = gid;
        }
        if let Some(mode) = matching_mode {
            combo.matching_mode = mode;
        }
        if let Some(cs) = case_sensitive {
            combo.case_sensitive = cs;
        }
        if let Some(en) = enabled {
            combo.enabled = en;
        }
        combo.modified_at = Utc::now();

        combo.validate()?;

        let updated = combo.clone();
        self.persist()?;
        Ok(updated)
    }

    /// Deletes a combo by ID.
    pub fn delete_combo(&mut self, id: Uuid) -> Result<(), ComboManagerError> {
        if !self.library.remove_combo(id) {
            return Err(ComboManagerError::ComboNotFound(id));
        }
        self.persist()?;
        Ok(())
    }

    /// Duplicates a combo, giving the copy a new ID and appended name.
    pub fn duplicate_combo(&mut self, id: Uuid) -> Result<Combo, ComboManagerError> {
        let original = self
            .library
            .combos
            .iter()
            .find(|c| c.id == id)
            .ok_or(ComboManagerError::ComboNotFound(id))?
            .clone();

        let now = Utc::now();
        let mut duplicate = original;
        duplicate.id = Uuid::new_v4();
        duplicate.name = format!("{} (copy)", duplicate.name);
        duplicate.use_count = 0;
        duplicate.last_used = None;
        duplicate.created_at = now;
        duplicate.modified_at = now;

        self.library.add_combo(duplicate.clone());
        self.persist()?;
        Ok(duplicate)
    }

    /// Moves a combo to a different group.
    pub fn move_combo_to_group(
        &mut self,
        combo_id: Uuid,
        group_id: Uuid,
    ) -> Result<(), ComboManagerError> {
        if !self.library.groups.iter().any(|g| g.id == group_id) {
            return Err(ComboManagerError::GroupNotFound(group_id));
        }

        let combo = self
            .library
            .combos
            .iter_mut()
            .find(|c| c.id == combo_id)
            .ok_or(ComboManagerError::ComboNotFound(combo_id))?;

        combo.group_id = group_id;
        combo.modified_at = Utc::now();

        self.persist()?;
        Ok(())
    }

    /// Toggles a combo's enabled state and returns the new state.
    pub fn toggle_combo(&mut self, id: Uuid) -> Result<bool, ComboManagerError> {
        let combo = self
            .library
            .combos
            .iter_mut()
            .find(|c| c.id == id)
            .ok_or(ComboManagerError::ComboNotFound(id))?;

        combo.enabled = !combo.enabled;
        combo.modified_at = Utc::now();
        let new_state = combo.enabled;

        self.persist()?;
        Ok(new_state)
    }

    // ── Group operations ────────────────────────────────────────────

    /// Returns all groups.
    pub fn get_all_groups(&self) -> Vec<Group> {
        self.library.groups.clone()
    }

    /// Returns a group by ID.
    pub fn get_group(&self, id: Uuid) -> Option<Group> {
        self.library.groups.iter().find(|g| g.id == id).cloned()
    }

    /// Creates a new group.
    pub fn create_group(
        &mut self,
        name: String,
        description: String,
    ) -> Result<Group, ComboManagerError> {
        let group = Group::with_description(name, description);
        self.library.add_group(group.clone());
        self.persist()?;
        Ok(group)
    }

    /// Updates an existing group.
    pub fn update_group(
        &mut self,
        id: Uuid,
        name: Option<String>,
        description: Option<String>,
    ) -> Result<Group, ComboManagerError> {
        let group = self
            .library
            .groups
            .iter_mut()
            .find(|g| g.id == id)
            .ok_or(ComboManagerError::GroupNotFound(id))?;

        if let Some(name) = name {
            group.name = name;
        }
        if let Some(desc) = description {
            group.description = desc;
        }
        group.modified_at = Utc::now();

        let updated = group.clone();
        self.persist()?;
        Ok(updated)
    }

    /// Deletes a group and moves its combos to the default group.
    /// The default group itself cannot be deleted.
    pub fn delete_group(&mut self, id: Uuid) -> Result<(), ComboManagerError> {
        // Prevent deleting default group
        let group = self
            .library
            .groups
            .iter()
            .find(|g| g.id == id)
            .ok_or(ComboManagerError::GroupNotFound(id))?;
        if group.name == "Default" {
            return Err(ComboManagerError::ValidationMessage(
                "Cannot delete the default group".to_string(),
            ));
        }

        // Ensure default group exists and get its ID
        let default_group = self.ensure_default_group()?;
        let default_id = default_group.id;

        // Move combos to default group
        for combo in self.library.combos.iter_mut() {
            if combo.group_id == id {
                combo.group_id = default_id;
            }
        }

        // Remove the group
        self.library.groups.retain(|g| g.id != id);
        self.persist()?;
        Ok(())
    }

    /// Toggles a group's enabled state. Also toggles all combos in the group.
    pub fn toggle_group(&mut self, id: Uuid) -> Result<bool, ComboManagerError> {
        let group = self
            .library
            .groups
            .iter_mut()
            .find(|g| g.id == id)
            .ok_or(ComboManagerError::GroupNotFound(id))?;

        group.enabled = !group.enabled;
        group.modified_at = Utc::now();
        let new_state = group.enabled;

        for combo in self.library.combos.iter_mut().filter(|c| c.group_id == id) {
            combo.enabled = new_state;
            combo.modified_at = Utc::now();
        }

        self.persist()?;
        Ok(new_state)
    }

    // ── Bulk operations ─────────────────────────────────────────────

    /// Merges parsed combos into the library and saves it once.
    ///
    /// Combos are validated like hand-created ones; invalid ones are skipped
    /// and reported. `conflict` decides about keywords that already exist in
    /// the library or earlier in the file. If saving fails nothing changes.
    pub fn import(
        &mut self,
        parsed: ParsedImport,
        conflict: ConflictResolution,
    ) -> Result<ImportResult, ComboManagerError> {
        let mut result = ImportResult {
            imported_count: 0,
            skipped_count: parsed.skipped_count,
            errors: parsed.errors,
        };
        let mut library = self.library.clone();
        let now = Utc::now();

        // Positions in `library.combos`; the first combo wins for a keyword.
        let mut by_keyword: HashMap<String, usize> = HashMap::new();
        let mut by_id: HashMap<Uuid, usize> = HashMap::new();
        for (i, combo) in library.combos.iter().enumerate() {
            by_keyword.entry(combo.keyword.clone()).or_insert(i);
            by_id.insert(combo.id, i);
        }
        let mut written: HashSet<usize> = HashSet::new();
        // Keywords that a renamed combo must not get, in lower case.
        let mut taken: HashSet<String> = library
            .combos
            .iter()
            .chain(&parsed.combos)
            .map(|c| c.keyword.to_lowercase())
            .collect();

        // Library groups for the group IDs used in the file, filled on demand
        // so that no group is created for combos that end up being skipped.
        let mut group_ids: HashMap<Uuid, Option<Uuid>> = HashMap::new();
        let used_groups: HashSet<Uuid> = parsed.combos.iter().map(|c| c.group_id).collect();

        for mut combo in parsed.combos {
            if let Err(e) = combo.validate() {
                let keyword = &combo.keyword;
                result.errors.push(format!("Combo '{keyword}': {e}"));
                result.skipped_count += 1;
                continue;
            }

            // Prefer the very same combo if several share the keyword.
            let existing = by_id
                .get(&combo.id)
                .filter(|&&i| library.combos[i].keyword == combo.keyword)
                .or_else(|| by_keyword.get(&combo.keyword))
                .copied();
            if existing.is_some() && conflict == ConflictResolution::Skip {
                result.skipped_count += 1;
                continue;
            }

            let group_id = *group_ids.entry(combo.group_id).or_insert_with(|| {
                match parsed.groups.iter().find(|g| g.id == combo.group_id) {
                    Some(group) => find_or_add_group(&mut library.groups, group),
                    None => {
                        let known = library.groups.iter().any(|g| g.id == combo.group_id);
                        known.then_some(combo.group_id)
                    }
                }
            });

            if let (Some(i), ConflictResolution::Overwrite) = (existing, conflict) {
                let old = &library.combos[i];
                library.combos[i] = Combo {
                    id: old.id,
                    group_id: group_id.unwrap_or(old.group_id),
                    use_count: old.use_count,
                    last_used: old.last_used,
                    created_at: old.created_at,
                    modified_at: now,
                    ..combo
                };
                // Replacing an entry of this same file does not add another one.
                if written.insert(i) {
                    result.imported_count += 1;
                } else {
                    result.skipped_count += 1;
                }
                continue;
            }

            if existing.is_some() {
                combo.keyword = unused_keyword(&combo.keyword, &taken);
                taken.insert(combo.keyword.to_lowercase());
            }
            combo.group_id = group_id.unwrap_or_else(|| default_group(&mut library).id);
            if combo.id.is_nil() || by_id.contains_key(&combo.id) {
                combo.id = Uuid::new_v4();
            }
            let i = library.combos.len();
            by_keyword.insert(combo.keyword.clone(), i);
            by_id.insert(combo.id, i);
            written.insert(i);
            library.add_combo(combo);
            result.imported_count += 1;
        }

        // Groups that were already empty in the file.
        for group in parsed.groups {
            if !used_groups.contains(&group.id) {
                find_or_add_group(&mut library.groups, &group);
            }
        }

        self.save_and_use(library)?;
        Ok(result)
    }

    /// Replaces the whole library, e.g. with the contents of a backup, and saves
    /// it. If saving fails nothing changes.
    ///
    /// Every combo is kept, but references are repaired and combos that fail
    /// validation are switched off: a one-letter loose keyword, for example, would
    /// expand inside almost every word. Returns how many were switched off.
    pub fn replace_library(
        &mut self,
        groups: Vec<Group>,
        combos: Vec<Combo>,
    ) -> Result<usize, ComboManagerError> {
        let mut library = ComboLibrary {
            version: self.library.version.clone(),
            groups,
            combos,
        };
        let mut seen = HashSet::new();
        library.groups.retain(|g| seen.insert(g.id));
        let default_id = default_group(&mut library).id;
        let group_ids: HashSet<Uuid> = library.groups.iter().map(|g| g.id).collect();

        let mut switched_off = 0;
        let mut seen = HashSet::new();
        for combo in &mut library.combos {
            if !group_ids.contains(&combo.group_id) {
                combo.group_id = default_id;
            }
            if !seen.insert(combo.id) {
                combo.id = Uuid::new_v4();
            }
            if combo.enabled && combo.validate().is_err() {
                combo.enabled = false;
                switched_off += 1;
            }
        }

        self.save_and_use(library)?;
        Ok(switched_off)
    }

    // ── Utility ────────────────────────────────────────────────────

    /// Check if a keyword is unique across all combos.
    /// Returns true if the keyword is unique (no duplicates found).
    /// `exclude_id` allows excluding a specific combo (for update operations).
    pub fn check_keyword_uniqueness(&self, keyword: &str, exclude_id: Option<Uuid>) -> bool {
        !self
            .library
            .combos
            .iter()
            .any(|c| c.keyword == keyword && exclude_id != Some(c.id))
    }

    /// Ensures a "Default" group exists. Creates one if none exists.
    /// Returns the default group.
    pub fn ensure_default_group(&mut self) -> Result<Group, ComboManagerError> {
        let group_count = self.library.groups.len();
        let group = default_group(&mut self.library).clone();
        if self.library.groups.len() != group_count {
            self.persist()?;
        }
        Ok(group)
    }

    // ── Internal ────────────────────────────────────────────────────

    /// Persists the current library state to disk.
    fn persist(&self) -> Result<(), ComboManagerError> {
        self.storage.save(&self.library)?;
        Ok(())
    }

    /// Saves `library` and only then makes it the current one.
    fn save_and_use(&mut self, library: ComboLibrary) -> Result<(), ComboManagerError> {
        self.storage.save(&library)?;
        self.library = library;
        Ok(())
    }

    /// Shrinks internal collections to fit their contents, releasing unused
    /// allocated memory (MT-1110).
    pub fn compact(&mut self) {
        self.library.combos.shrink_to_fit();
        self.library.groups.shrink_to_fit();
        tracing::debug!(
            "ComboManager compacted: {} combos, {} groups",
            self.library.combos.len(),
            self.library.groups.len(),
        );
    }

    /// Returns an approximate estimate of memory usage in bytes (MT-1110).
    ///
    /// This is a rough estimate based on the sizes of stored strings and
    /// struct overhead. It does not account for allocator overhead or
    /// alignment padding.
    pub fn memory_usage_estimate(&self) -> usize {
        let combo_size: usize = self
            .library
            .combos
            .iter()
            .map(|c| {
                std::mem::size_of::<Combo>()
                    + c.keyword.capacity()
                    + c.snippet.capacity()
                    + c.name.capacity()
                    + c.description.capacity()
            })
            .sum();

        let group_size: usize = self
            .library
            .groups
            .iter()
            .map(|g| {
                std::mem::size_of::<crate::models::group::Group>()
                    + g.name.capacity()
                    + g.description.capacity()
            })
            .sum();

        let vec_overhead = std::mem::size_of::<Vec<Combo>>()
            + std::mem::size_of::<Vec<crate::models::group::Group>>();

        combo_size + group_size + vec_overhead
    }

    /// Provides mutable access to the library (for testing only).
    #[cfg(test)]
    pub fn library_mut_for_testing(&mut self) -> &mut ComboLibrary {
        &mut self.library
    }
}

/// Returns the "Default" group, adding it if there is none.
fn default_group(library: &mut ComboLibrary) -> &Group {
    let index = match library.groups.iter().position(|g| g.name == "Default") {
        Some(index) => index,
        None => {
            library.add_group(Group::new("Default"));
            library.groups.len() - 1
        }
    };
    &library.groups[index]
}

/// Returns the ID of the library group with the same name as the imported
/// `group`, adding a copy if there is none. Nameless groups give `None`.
fn find_or_add_group(groups: &mut Vec<Group>, group: &Group) -> Option<Uuid> {
    let name = group.name.trim();
    if name.is_empty() {
        return None;
    }
    if let Some(existing) = groups.iter().find(|g| g.name == name) {
        return Some(existing.id);
    }
    let mut group = Group {
        name: name.to_string(),
        ..group.clone()
    };
    if group.id.is_nil() || groups.iter().any(|g| g.id == group.id) {
        group.id = Uuid::new_v4();
    }
    let id = group.id;
    groups.push(group);
    Some(id)
}

/// Appends the first number from 2 on that makes `keyword` unused. `taken`
/// holds lower-case keywords.
///
/// Only letters and digits can be part of a typed keyword: the input manager
/// clears its buffer on punctuation, so "sig-2" could never expand.
/// Matching runs on every key press, so "sig2" can only be typed in full while
/// "sig" itself is switched off or renamed.
fn unused_keyword(keyword: &str, taken: &HashSet<String>) -> String {
    (2..)
        .map(|n| format!("{keyword}{n}"))
        .find(|candidate| !taken.contains(&candidate.to_lowercase()))
        .expect("the range is endless")
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    fn make_manager() -> ComboManager {
        let tmp = tempdir().expect("tempdir");
        let path = tmp.path().join("combos.json");
        let _ = tmp.keep();
        let storage = ComboStorage::new(path);
        let mut library = ComboLibrary::new("1.0");
        let group = Group::new("Default");
        library.add_group(group);
        ComboManager::with_library(library, storage)
    }

    fn default_group_id(mgr: &ComboManager) -> Uuid {
        mgr.get_all_groups()[0].id
    }

    #[test]
    fn test_create_combo() {
        let mut mgr = make_manager();
        let gid = default_group_id(&mgr);
        let combo = mgr
            .create_combo(
                "Sig".into(),
                "sig".into(),
                "Regards".into(),
                gid,
                MatchingMode::Strict,
                false,
            )
            .unwrap();
        assert_eq!(combo.keyword, "sig");
        assert_eq!(mgr.get_all_combos().len(), 1);
    }

    #[test]
    fn test_get_combo() {
        let mut mgr = make_manager();
        let gid = default_group_id(&mgr);
        let combo = mgr
            .create_combo(
                "Sig".into(),
                "sig".into(),
                "Regards".into(),
                gid,
                MatchingMode::Strict,
                false,
            )
            .unwrap();
        let found = mgr.get_combo(combo.id);
        assert!(found.is_some());
        assert_eq!(found.unwrap().id, combo.id);
    }

    #[test]
    fn test_get_combo_not_found() {
        let mgr = make_manager();
        assert!(mgr.get_combo(Uuid::new_v4()).is_none());
    }

    #[test]
    fn test_update_combo() {
        let mut mgr = make_manager();
        let gid = default_group_id(&mgr);
        let combo = mgr
            .create_combo(
                "Sig".into(),
                "sig".into(),
                "Regards".into(),
                gid,
                MatchingMode::Strict,
                false,
            )
            .unwrap();
        let updated = mgr
            .update_combo(
                combo.id,
                Some("Signature".into()),
                None,
                None,
                None,
                None,
                None,
                None,
            )
            .unwrap();
        assert_eq!(updated.name, "Signature");
        assert_eq!(updated.keyword, "sig");
    }

    #[test]
    fn test_delete_combo() {
        let mut mgr = make_manager();
        let gid = default_group_id(&mgr);
        let combo = mgr
            .create_combo(
                "Sig".into(),
                "sig".into(),
                "Regards".into(),
                gid,
                MatchingMode::Strict,
                false,
            )
            .unwrap();
        mgr.delete_combo(combo.id).unwrap();
        assert!(mgr.get_all_combos().is_empty());
    }

    #[test]
    fn test_delete_combo_not_found() {
        let mut mgr = make_manager();
        let result = mgr.delete_combo(Uuid::new_v4());
        assert!(result.is_err());
    }

    #[test]
    fn test_duplicate_combo() {
        let mut mgr = make_manager();
        let gid = default_group_id(&mgr);
        let combo = mgr
            .create_combo(
                "Sig".into(),
                "sig".into(),
                "Regards".into(),
                gid,
                MatchingMode::Strict,
                false,
            )
            .unwrap();
        let dup = mgr.duplicate_combo(combo.id).unwrap();
        assert_ne!(dup.id, combo.id);
        assert_eq!(dup.name, "Sig (copy)");
        assert_eq!(dup.keyword, "sig");
        assert_eq!(mgr.get_all_combos().len(), 2);
    }

    #[test]
    fn test_move_combo_to_group() {
        let mut mgr = make_manager();
        let gid = default_group_id(&mgr);
        let g2 = mgr.create_group("Other".into(), "".into()).unwrap();
        let combo = mgr
            .create_combo(
                "Sig".into(),
                "sig".into(),
                "Regards".into(),
                gid,
                MatchingMode::Strict,
                false,
            )
            .unwrap();
        mgr.move_combo_to_group(combo.id, g2.id).unwrap();
        assert_eq!(mgr.get_combo(combo.id).unwrap().group_id, g2.id);
    }

    #[test]
    fn test_toggle_combo() {
        let mut mgr = make_manager();
        let gid = default_group_id(&mgr);
        let combo = mgr
            .create_combo(
                "Sig".into(),
                "sig".into(),
                "Regards".into(),
                gid,
                MatchingMode::Strict,
                false,
            )
            .unwrap();
        assert!(combo.enabled);
        let state = mgr.toggle_combo(combo.id).unwrap();
        assert!(!state);
        let state = mgr.toggle_combo(combo.id).unwrap();
        assert!(state);
    }

    #[test]
    fn test_create_group() {
        let mut mgr = make_manager();
        let group = mgr.create_group("New".into(), "desc".into()).unwrap();
        assert_eq!(group.name, "New");
        assert_eq!(mgr.get_all_groups().len(), 2);
    }

    #[test]
    fn test_update_group() {
        let mut mgr = make_manager();
        let gid = default_group_id(&mgr);
        let updated = mgr.update_group(gid, Some("Renamed".into()), None).unwrap();
        assert_eq!(updated.name, "Renamed");
    }

    #[test]
    fn test_delete_group_moves_combos_to_default() {
        let mut mgr = make_manager();
        let default_gid = default_group_id(&mgr);
        let other = mgr.create_group("Other".into(), "".into()).unwrap();
        let combo = mgr
            .create_combo(
                "Sig".into(),
                "sig".into(),
                "Regards".into(),
                other.id,
                MatchingMode::Strict,
                false,
            )
            .unwrap();
        mgr.delete_group(other.id).unwrap();
        // Combo should be moved to default group, not deleted
        assert_eq!(mgr.get_all_combos().len(), 1);
        assert_eq!(mgr.get_combo(combo.id).unwrap().group_id, default_gid);
    }

    #[test]
    fn test_cannot_delete_default_group() {
        let mut mgr = make_manager();
        let gid = default_group_id(&mgr);
        let result = mgr.delete_group(gid);
        assert!(result.is_err());
    }

    #[test]
    fn test_toggle_group() {
        let mut mgr = make_manager();
        let gid = default_group_id(&mgr);
        mgr.create_combo(
            "Sig".into(),
            "sig".into(),
            "Regards".into(),
            gid,
            MatchingMode::Strict,
            false,
        )
        .unwrap();
        let state = mgr.toggle_group(gid).unwrap();
        assert!(!state);
        assert!(!mgr.get_all_combos()[0].enabled);
    }

    #[test]
    fn test_check_keyword_uniqueness() {
        let mut mgr = make_manager();
        let gid = default_group_id(&mgr);
        let combo = mgr
            .create_combo(
                "Sig".into(),
                "sig".into(),
                "Regards".into(),
                gid,
                MatchingMode::Strict,
                false,
            )
            .unwrap();

        // "sig" is taken
        assert!(!mgr.check_keyword_uniqueness("sig", None));
        // "sig" is unique if we exclude the combo that owns it
        assert!(mgr.check_keyword_uniqueness("sig", Some(combo.id)));
        // "other" is unique
        assert!(mgr.check_keyword_uniqueness("other", None));
    }

    #[test]
    fn test_ensure_default_group_idempotent() {
        let mut mgr = make_manager();
        let g1 = mgr.ensure_default_group().unwrap();
        let g2 = mgr.ensure_default_group().unwrap();
        assert_eq!(g1.id, g2.id);
        // Should still have exactly one "Default" group
        let default_count = mgr
            .get_all_groups()
            .iter()
            .filter(|g| g.name == "Default")
            .count();
        assert_eq!(default_count, 1);
    }

    // ── MT-1110: Memory optimization tests ─────────────────────

    #[test]
    fn test_compact() {
        let mut mgr = make_manager();
        let gid = default_group_id(&mgr);
        for i in 0..10 {
            mgr.create_combo(
                format!("Combo {}", i),
                format!("kw{:02}", i),
                format!("Snippet {}", i),
                gid,
                MatchingMode::Strict,
                false,
            )
            .unwrap();
        }
        // Delete half
        let combos = mgr.get_all_combos();
        for combo in combos.iter().take(5) {
            mgr.delete_combo(combo.id).unwrap();
        }
        // Compact should not panic
        mgr.compact();
        assert_eq!(mgr.get_all_combos().len(), 5);
    }

    #[test]
    fn test_memory_usage_estimate() {
        let mgr = make_manager();
        let estimate = mgr.memory_usage_estimate();
        // Should be non-zero (at least the Default group exists)
        assert!(estimate > 0);
    }

    #[test]
    fn test_memory_usage_grows_with_combos() {
        let mut mgr = make_manager();
        let gid = default_group_id(&mgr);
        let before = mgr.memory_usage_estimate();
        mgr.create_combo(
            "Big".into(),
            "big".into(),
            "x".repeat(10000),
            gid,
            MatchingMode::Strict,
            false,
        )
        .unwrap();
        let after = mgr.memory_usage_estimate();
        assert!(after > before);
    }

    #[test]
    fn test_create_combo_invalid_group() {
        let mut mgr = make_manager();
        let result = mgr.create_combo(
            "Sig".into(),
            "sig".into(),
            "Regards".into(),
            Uuid::new_v4(),
            MatchingMode::Strict,
            false,
        );
        assert!(result.is_err());
    }

    // ── Import and restore ──────────────────────────────────────

    /// A manager with a "Default" group holding "sig" -> "old", and its file.
    fn library_with_sig() -> (tempfile::TempDir, std::path::PathBuf, ComboManager) {
        let tmp = tempdir().expect("tempdir");
        let path = tmp.path().join("combos.json");
        let mut mgr = ComboManager::new(ComboStorage::new(path.clone())).unwrap();
        let gid = default_group_id(&mgr);
        mgr.create_combo(
            "Sig".into(),
            "sig".into(),
            "old".into(),
            gid,
            MatchingMode::Strict,
            false,
        )
        .unwrap();
        (tmp, path, mgr)
    }

    fn combo(keyword: &str, snippet: &str, group_id: Uuid) -> Combo {
        ComboBuilder::new()
            .name(keyword)
            .keyword(keyword)
            .snippet(snippet)
            .group_id(group_id)
            .build()
            .unwrap()
    }

    fn parsed(combos: Vec<Combo>, groups: Vec<Group>) -> ParsedImport {
        ParsedImport {
            combos,
            groups,
            ..Default::default()
        }
    }

    fn pairs(mgr: &ComboManager) -> Vec<(String, String)> {
        mgr.get_all_combos()
            .into_iter()
            .map(|c| (c.keyword, c.snippet))
            .collect()
    }

    fn pair(keyword: &str, snippet: &str) -> (String, String) {
        (keyword.to_string(), snippet.to_string())
    }

    #[test]
    fn test_import_skip_keeps_existing_and_persists_new() {
        let (_tmp, path, mut mgr) = library_with_sig();
        let combos = vec![
            combo("sig", "new", Uuid::nil()),
            combo("addr", "street", Uuid::nil()),
        ];

        let result = mgr
            .import(parsed(combos, vec![]), ConflictResolution::Skip)
            .unwrap();

        assert_eq!((result.imported_count, result.skipped_count), (1, 1));
        assert!(result.errors.is_empty());
        let expected = vec![pair("sig", "old"), pair("addr", "street")];
        assert_eq!(pairs(&mgr), expected);
        let reloaded = ComboManager::new(ComboStorage::new(path)).unwrap();
        assert_eq!(pairs(&reloaded), expected);
    }

    #[test]
    fn test_import_overwrite_replaces_existing_in_place() {
        let (_tmp, path, mut mgr) = library_with_sig();
        let before = mgr.get_all_combos()[0].clone();
        mgr.library_mut_for_testing().combos[0].use_count = 7;

        let result = mgr
            .import(
                parsed(vec![combo("sig", "new", Uuid::nil())], vec![]),
                ConflictResolution::Overwrite,
            )
            .unwrap();

        assert_eq!((result.imported_count, result.skipped_count), (1, 0));
        let after = mgr.get_all_combos();
        assert_eq!(after.len(), 1);
        assert_eq!(after[0].snippet, "new");
        assert_eq!(after[0].id, before.id);
        assert_eq!(after[0].created_at, before.created_at);
        assert_eq!(after[0].use_count, 7);
        // The file names no group, so the combo stays where the user put it.
        assert_eq!(after[0].group_id, before.group_id);
        let reloaded = ComboManager::new(ComboStorage::new(path)).unwrap();
        assert_eq!(pairs(&reloaded), vec![pair("sig", "new")]);
    }

    #[test]
    fn test_import_overwrite_own_export_updates_each_duplicate_keyword() {
        let (_tmp, _path, mut mgr) = library_with_sig();
        let first = mgr.get_all_combos()[0].clone();
        let second = mgr.duplicate_combo(first.id).unwrap();
        let mut exported = mgr.get_all_combos();
        exported[0].snippet = "first".into();
        exported[1].snippet = "second".into();

        let result = mgr
            .import(parsed(exported, vec![]), ConflictResolution::Overwrite)
            .unwrap();

        assert_eq!((result.imported_count, result.skipped_count), (2, 0));
        assert_eq!(mgr.get_combo(first.id).unwrap().snippet, "first");
        assert_eq!(mgr.get_combo(second.id).unwrap().snippet, "second");
    }

    #[test]
    fn test_import_rename_only_renames_conflicts() {
        let (_tmp, _path, mut mgr) = library_with_sig();
        let combos = vec![
            combo("sig", "new", Uuid::nil()),
            combo("addr", "street", Uuid::nil()),
            combo("sig", "newer", Uuid::nil()),
        ];

        let result = mgr
            .import(parsed(combos, vec![]), ConflictResolution::Rename)
            .unwrap();

        assert_eq!((result.imported_count, result.skipped_count), (3, 0));
        assert_eq!(
            pairs(&mgr),
            vec![
                pair("sig", "old"),
                pair("sig2", "new"),
                pair("addr", "street"),
                pair("sig3", "newer"),
            ]
        );
    }

    #[test]
    fn test_import_rename_avoids_every_keyword_in_library_and_file() {
        let (_tmp, _path, mut mgr) = library_with_sig();
        let gid = default_group_id(&mgr);
        mgr.library_mut_for_testing()
            .add_combo(combo("SIG2", "upper", gid));
        // "Sig3" comes later in the file and has to keep its own keyword.
        let combos = vec![
            combo("sig", "new", Uuid::nil()),
            combo("Sig3", "own", Uuid::nil()),
        ];

        mgr.import(parsed(combos, vec![]), ConflictResolution::Rename)
            .unwrap();

        assert_eq!(
            pairs(&mgr),
            vec![
                pair("sig", "old"),
                pair("SIG2", "upper"),
                pair("sig4", "new"),
                pair("Sig3", "own"),
            ]
        );
    }

    #[test]
    fn test_import_duplicates_inside_the_file() {
        let combos = || {
            vec![
                combo("addr", "first", Uuid::nil()),
                combo("addr", "last", Uuid::nil()),
            ]
        };
        for (conflict, kept) in [
            (ConflictResolution::Skip, "first"),
            (ConflictResolution::Overwrite, "last"),
        ] {
            let (_tmp, _path, mut mgr) = library_with_sig();
            let result = mgr.import(parsed(combos(), vec![]), conflict).unwrap();
            assert_eq!((result.imported_count, result.skipped_count), (1, 1));
            assert_eq!(pairs(&mgr), vec![pair("sig", "old"), pair("addr", kept)]);
        }
    }

    #[test]
    fn test_import_skips_and_reports_invalid_combos() {
        let (_tmp, _path, mut mgr) = library_with_sig();
        let mut short = combo("xx", "text", Uuid::nil());
        short.keyword = "x".into();
        let mut empty = combo("empty", "text", Uuid::nil());
        empty.snippet = String::new();
        let input = ParsedImport {
            combos: vec![short, empty, combo("addr", "street", Uuid::nil())],
            skipped_count: 1,
            errors: vec!["Line 2: too few fields".into()],
            ..Default::default()
        };

        let result = mgr.import(input, ConflictResolution::Skip).unwrap();

        assert_eq!((result.imported_count, result.skipped_count), (1, 3));
        assert_eq!(result.errors.len(), 3);
        assert!(result.errors[1].contains("'x'"), "{:?}", result.errors);
        assert!(result.errors[2].contains("'empty'"), "{:?}", result.errors);
        assert_eq!(mgr.get_all_combos().len(), 2);
    }

    #[test]
    fn test_import_maps_groups_by_name_and_creates_missing_ones() {
        let (_tmp, _path, mut mgr) = library_with_sig();
        let existing = mgr.create_group("Email".into(), "mine".into()).unwrap();
        let file_email = Group::new("Email");
        let file_default = Group::new("Default");
        let file_new = Group::with_description("Work", "from file");
        let file_empty = Group::new("Empty");
        let combos = vec![
            combo("aa", "1", file_email.id),
            combo("bb", "2", file_default.id),
            combo("cc", "3", file_new.id),
            combo("dd", "4", file_new.id),
            combo("ee", "5", Uuid::nil()),
            combo("ff", "6", Uuid::new_v4()),
        ];
        let groups = vec![file_email, file_default, file_new, file_empty];

        mgr.import(parsed(combos, groups), ConflictResolution::Skip)
            .unwrap();

        let groups = mgr.get_all_groups();
        let names: Vec<&str> = groups.iter().map(|g| g.name.as_str()).collect();
        assert_eq!(names, vec!["Default", "Email", "Work", "Empty"]);
        assert_eq!(groups[1].description, "mine");
        assert_eq!(groups[2].description, "from file");
        let group_of = |keyword: &str| {
            mgr.get_all_combos()
                .into_iter()
                .find(|c| c.keyword == keyword)
                .unwrap()
                .group_id
        };
        assert_eq!(group_of("aa"), existing.id);
        assert_eq!(group_of("bb"), groups[0].id);
        assert_eq!(group_of("cc"), groups[2].id);
        assert_eq!(group_of("dd"), groups[2].id);
        assert_eq!(group_of("ee"), groups[0].id);
        assert_eq!(group_of("ff"), groups[0].id);
    }

    #[test]
    fn test_import_does_not_create_groups_for_skipped_combos() {
        let (_tmp, _path, mut mgr) = library_with_sig();
        let work = Group::new("Work");
        let combos = vec![combo("sig", "new", work.id)];

        mgr.import(parsed(combos, vec![work]), ConflictResolution::Skip)
            .unwrap();

        assert_eq!(mgr.get_all_groups().len(), 1);
    }

    #[test]
    fn test_import_replaces_colliding_ids() {
        let (_tmp, _path, mut mgr) = library_with_sig();
        let existing = mgr.get_all_combos()[0].clone();
        let mut same_id = combo("addr", "street", Uuid::nil());
        same_id.id = existing.id;
        let mut nil_id = combo("phone", "555", Uuid::nil());
        nil_id.id = Uuid::nil();
        let mut group = Group::new("Work");
        group.id = mgr.get_all_groups()[0].id;
        let mut in_work = combo("work", "text", Uuid::nil());
        in_work.group_id = group.id;

        mgr.import(
            parsed(vec![same_id, nil_id, in_work], vec![group]),
            ConflictResolution::Skip,
        )
        .unwrap();

        let combos = mgr.get_all_combos();
        let ids: std::collections::HashSet<Uuid> = combos.iter().map(|c| c.id).collect();
        assert_eq!(ids.len(), 4);
        assert!(!ids.contains(&Uuid::nil()));
        let groups = mgr.get_all_groups();
        assert_eq!(groups.len(), 2);
        assert_ne!(groups[0].id, groups[1].id);
        assert_eq!(combos[3].group_id, groups[1].id);
    }

    /// A manager whose file cannot be written: its parent "directory" is a file.
    fn unsaveable_manager(tmp: &tempfile::TempDir) -> ComboManager {
        let blocker = tmp.path().join("blocker");
        std::fs::write(&blocker, "").unwrap();
        let group = Group::new("Default");
        let mut library = ComboLibrary::new("1.0");
        library.add_combo(combo("sig", "old", group.id));
        library.add_group(group);
        ComboManager::with_library(library, ComboStorage::new(blocker.join("combos.json")))
    }

    #[test]
    fn test_import_and_replace_change_nothing_when_saving_fails() {
        let tmp = tempdir().unwrap();
        let mut mgr = unsaveable_manager(&tmp);
        let combos = vec![combo("addr", "street", Uuid::nil())];

        let import = mgr.import(
            parsed(combos.clone(), vec![Group::new("Work")]),
            ConflictResolution::Overwrite,
        );
        assert!(matches!(import, Err(ComboManagerError::Storage(_))));
        let replace = mgr.replace_library(vec![], combos);
        assert!(matches!(replace, Err(ComboManagerError::Storage(_))));

        assert_eq!(pairs(&mgr), vec![pair("sig", "old")]);
        assert_eq!(mgr.get_all_groups().len(), 1);
    }

    #[test]
    fn test_replace_library_swaps_everything_and_persists() {
        let (_tmp, path, mut mgr) = library_with_sig();
        let default = Group::new("Default");
        let work = Group::new("Work");
        let combos = vec![combo("addr", "street", work.id)];

        let switched_off = mgr
            .replace_library(vec![default.clone(), work.clone()], combos.clone())
            .unwrap();

        assert_eq!(switched_off, 0);
        assert_eq!(mgr.get_all_combos(), combos);
        assert_eq!(mgr.get_all_groups(), vec![default, work]);
        let reloaded = ComboManager::new(ComboStorage::new(path)).unwrap();
        assert_eq!(reloaded.get_all_combos(), combos);
    }

    #[test]
    fn test_replace_library_repairs_references_and_switches_off_invalid_combos() {
        let (_tmp, _path, mut mgr) = library_with_sig();
        let lost = combo("lost", "text", Uuid::new_v4());
        let mut same_id = combo("other", "text", Uuid::nil());
        same_id.id = lost.id;
        let mut invalid = combo("invalid", "text", Uuid::nil());
        invalid.keyword = "e".into();
        invalid.matching_mode = MatchingMode::Loose;

        let switched_off = mgr
            .replace_library(vec![], vec![lost, same_id, invalid])
            .unwrap();

        assert_eq!(switched_off, 1);
        let groups = mgr.get_all_groups();
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].name, "Default");
        let combos = mgr.get_all_combos();
        assert_eq!(combos.len(), 3);
        assert!(combos.iter().all(|c| c.group_id == groups[0].id));
        assert_ne!(combos[0].id, combos[1].id);
        assert!(combos[0].enabled && combos[1].enabled && !combos[2].enabled);
    }
}
