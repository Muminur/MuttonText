//! Business logic for managing combos and groups.
//!
//! `ComboManager` wraps a `ComboLibrary` and provides CRUD operations
//! for combos and groups, with persistence via `ComboStorage`.

use std::collections::{HashMap, HashSet};

use chrono::Utc;
use serde::Serialize;
use thiserror::Error;
use uuid::Uuid;

use crate::managers::combo_storage::ComboStorage;
use crate::managers::expansion_pipeline::update_usage_stats;
use crate::managers::import_manager::{ConflictResolution, ImportResult, ParsedImport};
use crate::managers::storage::StorageError;
use crate::models::combo::{Combo, ComboBuilder, ComboValidationError};
use crate::models::group::{same_group_name, Group, MAX_GROUP_NAME_CHARS};
use crate::models::library::ComboLibrary;
use crate::models::matching::MatchingMode;

/// Name of the default group in a new library. It is only a name: the group
/// itself is recognised by its `is_default` flag and can be renamed.
const DEFAULT_GROUP_NAME: &str = "Default";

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

/// The fields of a combo that an update changes. `None` keeps the old value.
#[derive(Debug, Clone, Default)]
pub struct ComboChanges {
    pub name: Option<String>,
    pub description: Option<String>,
    pub keyword: Option<String>,
    pub snippet: Option<String>,
    pub group_id: Option<Uuid>,
    pub matching_mode: Option<MatchingMode>,
    pub case_sensitive: Option<bool>,
    pub enabled: Option<bool>,
}

impl ComboChanges {
    fn apply_to(self, combo: Combo) -> Combo {
        Combo {
            name: self.name.unwrap_or(combo.name),
            description: self.description.unwrap_or(combo.description),
            keyword: self.keyword.unwrap_or(combo.keyword),
            snippet: self.snippet.unwrap_or(combo.snippet),
            group_id: self.group_id.unwrap_or(combo.group_id),
            matching_mode: self.matching_mode.unwrap_or(combo.matching_mode),
            case_sensitive: self.case_sensitive.unwrap_or(combo.case_sensitive),
            enabled: self.enabled.unwrap_or(combo.enabled),
            ..combo
        }
    }
}

/// A combo that `ComboManager::set_combos_enabled` could not switch on.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RefusedCombo {
    pub id: Uuid,
    pub keyword: String,
    pub reason: String,
}

/// Manages the in-memory combo library and persists changes to disk.
///
/// Every change is made to a copy of the library, which is saved before it
/// becomes the current one. An operation that fails therefore changes nothing.
pub struct ComboManager {
    library: ComboLibrary,
    storage: ComboStorage,
    has_unsaved_repairs: bool,
    has_unsaved_uses: bool,
}

impl ComboManager {
    /// Creates a new `ComboManager` by loading the library from the given storage.
    pub fn new(storage: ComboStorage) -> Result<Self, ComboManagerError> {
        let mut manager = Self::with_library(storage.load()?, storage);
        manager.save_repairs()?;
        Ok(manager)
    }

    /// Creates a `ComboManager` for a library that has already been loaded. The
    /// library is repaired in memory only, see `save_repairs`.
    pub fn with_library(mut library: ComboLibrary, storage: ComboStorage) -> Self {
        // A file of a newer version stays complete until the first real change.
        let has_left_out = !storage.left_out().is_empty() && storage.newer_version().is_none();
        let has_unsaved_repairs = repair_library(&mut library) || has_left_out;
        Self {
            library,
            storage,
            has_unsaved_repairs,
            has_unsaved_uses: false,
        }
    }

    /// Saves the library if it had to be repaired or upgraded after loading.
    pub fn save_repairs(&mut self) -> Result<(), ComboManagerError> {
        if self.has_unsaved_repairs {
            self.storage.save(&self.library)?;
            self.has_unsaved_repairs = false;
        }
        Ok(())
    }

    /// Counts an expansion of a combo. It is saved with the next change of the
    /// library or by `save_uses`. The combo may have been deleted by now.
    pub fn record_use(&mut self, id: Uuid) {
        if let Ok(combo) = find_combo(&mut self.library, id) {
            update_usage_stats(combo);
            self.has_unsaved_uses = true;
        }
    }

    /// Saves the library if there are expansions that have not been saved yet.
    ///
    /// The user has not asked for this, so nothing may get lost: if the file has
    /// been changed by another program or a newer version of the app, the uses stay
    /// in memory until the next change.
    pub fn save_uses(&mut self) -> Result<(), ComboManagerError> {
        if !self.has_unsaved_uses {
            return Ok(());
        }
        let on_disk = self.storage.reload()?;
        let is_newer = self.storage.newer_version().is_some();
        let is_same = on_disk.is_some_and(|l| without_uses(&l) == without_uses(&self.library));
        if is_newer || !is_same {
            tracing::info!("The use counts are not saved, the combo library has changed");
            return Ok(());
        }
        self.storage.save(&self.library)?;
        self.has_unsaved_uses = false;
        Ok(())
    }

    // ── Combo operations ────────────────────────────────────────────

    /// Returns all combos.
    pub fn get_all_combos(&self) -> Vec<Combo> {
        self.library.combos.clone()
    }

    /// Returns the combos that can expand: those that are enabled themselves
    /// and belong to an enabled group.
    pub fn active_combos(&self) -> Vec<Combo> {
        let groups = self.library.groups.iter();
        let enabled_groups: HashSet<Uuid> = groups.filter(|g| g.enabled).map(|g| g.id).collect();
        let combos = self.library.combos.iter();
        combos
            .filter(|c| c.enabled && enabled_groups.contains(&c.group_id))
            .cloned()
            .collect()
    }

    /// Returns a combo by ID, or `None` if not found.
    pub fn get_combo(&self, id: Uuid) -> Option<Combo> {
        self.library.combos.iter().find(|c| c.id == id).cloned()
    }

    /// Creates a new combo and persists the library.
    pub fn create_combo(&mut self, combo: ComboBuilder) -> Result<Combo, ComboManagerError> {
        let combo = combo.build()?;
        self.change(|library| {
            find_group(library, combo.group_id)?;
            check_keyword_is_free(library, &combo, None)?;
            library.add_combo(combo.clone());
            Ok(combo)
        })
    }

    /// Updates an existing combo.
    pub fn update_combo(
        &mut self,
        id: Uuid,
        changes: ComboChanges,
    ) -> Result<Combo, ComboManagerError> {
        self.change(|library| {
            if let Some(group_id) = changes.group_id {
                find_group(library, group_id)?;
            }
            let before = find_combo(library, id)?.clone();
            let mut combo = changes.apply_to(before.clone());
            combo.modified_at = Utc::now();
            combo.normalize_and_validate()?;
            check_keyword_is_free(library, &combo, Some(&before))?;

            *find_combo(library, id)? = combo.clone();
            Ok(combo)
        })
    }

    /// Deletes a combo by ID.
    pub fn delete_combo(&mut self, id: Uuid) -> Result<(), ComboManagerError> {
        self.change(|library| {
            if !library.remove_combo(id) {
                return Err(ComboManagerError::ComboNotFound(id));
            }
            Ok(())
        })
    }

    /// Duplicates a combo, giving the copy a new ID and appended name.
    ///
    /// The copy has the same keyword, so it is switched off until the user has
    /// given it another one.
    pub fn duplicate_combo(&mut self, id: Uuid) -> Result<Combo, ComboManagerError> {
        self.change(|library| {
            let original = find_combo(library, id)?;
            let now = Utc::now();
            let duplicate = Combo {
                id: Uuid::new_v4(),
                name: format!("{} (copy)", original.name),
                enabled: false,
                use_count: 0,
                last_used: None,
                created_at: now,
                modified_at: now,
                ..original.clone()
            };
            library.add_combo(duplicate.clone());
            Ok(duplicate)
        })
    }

    /// Moves a combo to a different group.
    pub fn move_combo_to_group(
        &mut self,
        combo_id: Uuid,
        group_id: Uuid,
    ) -> Result<(), ComboManagerError> {
        self.change(|library| {
            find_group(library, group_id)?;
            let combo = find_combo(library, combo_id)?;
            combo.group_id = group_id;
            combo.modified_at = Utc::now();
            Ok(())
        })
    }

    /// Toggles a combo's enabled state and returns the new state.
    pub fn toggle_combo(&mut self, id: Uuid) -> Result<bool, ComboManagerError> {
        self.change(|library| {
            let before = find_combo(library, id)?.clone();
            let combo = Combo {
                enabled: !before.enabled,
                modified_at: Utc::now(),
                ..before.clone()
            };
            if combo.enabled {
                combo.validate()?;
                check_keyword_is_free(library, &combo, Some(&before))?;
            }
            let new_state = combo.enabled;
            *find_combo(library, id)? = combo;
            Ok(new_state)
        })
    }

    /// Switches combos on or off and saves the library once. Returns those that
    /// stay switched off because they cannot expand or because their keyword is
    /// used by another enabled combo, which can be an earlier one in `ids`.
    pub fn set_combos_enabled(
        &mut self,
        ids: &[Uuid],
        enabled: bool,
    ) -> Result<Vec<RefusedCombo>, ComboManagerError> {
        self.change(|library| {
            let combos = &mut library.combos;
            let mut positions = HashMap::new();
            // Positions of the enabled combos. Keywords are in lower case, so that
            // all candidates for `Combo::conflicts_with` are found together.
            let mut enabled_by_keyword: HashMap<String, Vec<usize>> = HashMap::new();
            for (i, combo) in combos.iter().enumerate() {
                positions.insert(combo.id, i);
                if combo.enabled {
                    let keyword = combo.keyword.to_lowercase();
                    enabled_by_keyword.entry(keyword).or_default().push(i);
                }
            }

            let now = Utc::now();
            let mut refused = Vec::new();
            for id in ids {
                let position = positions.get(id).copied();
                let i = position.ok_or(ComboManagerError::ComboNotFound(*id))?;
                if combos[i].enabled == enabled {
                    continue;
                }
                let combo = Combo {
                    enabled,
                    modified_at: now,
                    ..combos[i].clone()
                };
                if enabled {
                    let keyword = combo.keyword.to_lowercase();
                    let same_keyword = enabled_by_keyword.entry(keyword).or_default();
                    let mut others = same_keyword.iter().map(|&i| &combos[i]);
                    let reason = match combo.validate() {
                        Err(e) => Some(e.to_string()),
                        Ok(()) => others
                            .find(|other| combo.conflicts_with(other))
                            .map(|other| keyword_in_use(&combo, other)),
                    };
                    if let Some(reason) = reason {
                        refused.push(RefusedCombo {
                            id: combo.id,
                            keyword: combo.keyword,
                            reason,
                        });
                        continue;
                    }
                    same_keyword.push(i);
                }
                combos[i] = combo;
            }
            Ok(refused)
        })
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
        enabled: bool,
    ) -> Result<Group, ComboManagerError> {
        self.change(|library| {
            let name = check_group_name(library, &name, None)?;
            let mut group = Group::with_description(name, description);
            group.enabled = enabled;
            library.add_group(group.clone());
            Ok(group)
        })
    }

    /// Updates an existing group.
    pub fn update_group(
        &mut self,
        id: Uuid,
        name: Option<String>,
        description: Option<String>,
        enabled: Option<bool>,
    ) -> Result<Group, ComboManagerError> {
        self.change(|library| {
            let mut group = find_group(library, id)?.clone();
            if let Some(name) = name {
                // An old library may contain names that are not allowed any more.
                // They must not keep the user from editing the description.
                if name.trim() != group.name.trim() {
                    group.name = check_group_name(library, &name, Some(id))?;
                }
            }
            if let Some(desc) = description {
                group.description = desc;
            }
            group.enabled = enabled.unwrap_or(group.enabled);
            group.modified_at = Utc::now();

            *find_group(library, id)? = group.clone();
            Ok(group)
        })
    }

    /// Deletes a group and moves its combos to the default group.
    /// The default group itself cannot be deleted.
    ///
    /// Combos of a disabled group are switched off: they did not expand before
    /// and must not start to because their group is gone.
    pub fn delete_group(&mut self, id: Uuid) -> Result<(), ComboManagerError> {
        self.change(|library| {
            let group = find_group(library, id)?.clone();
            if group.is_default {
                return Err(ComboManagerError::ValidationMessage(
                    "Cannot delete the default group".to_string(),
                ));
            }
            let default_id = library.groups[default_group_index(library)].id;
            for combo in library.combos.iter_mut().filter(|c| c.group_id == id) {
                combo.group_id = default_id;
                combo.enabled &= group.enabled;
            }
            library.groups.retain(|g| g.id != id);
            Ok(())
        })
    }

    /// Toggles a group's enabled state and returns the new state. The combos in
    /// the group keep their own state, see `active_combos`.
    pub fn toggle_group(&mut self, id: Uuid) -> Result<bool, ComboManagerError> {
        self.change(|library| {
            let group = find_group(library, id)?;
            group.enabled = !group.enabled;
            group.modified_at = Utc::now();
            Ok(group.enabled)
        })
    }

    /// Puts the groups into the order of `ids`, which has to contain every group
    /// once. The order is that of the groups in the library file.
    pub fn reorder_groups(&mut self, ids: &[Uuid]) -> Result<(), ComboManagerError> {
        self.change(|library| {
            let groups = library.groups.drain(..).map(|g| (g.id, g));
            let mut groups: HashMap<Uuid, Group> = groups.collect();
            let ordered: Option<Vec<Group>> = ids.iter().map(|id| groups.remove(id)).collect();
            match ordered {
                Some(ordered) if groups.is_empty() => {
                    library.groups = ordered;
                    Ok(())
                }
                _ => Err(ComboManagerError::ValidationMessage(
                    "The order does not contain every group exactly once".to_string(),
                )),
            }
        })
    }

    // ── Bulk operations ─────────────────────────────────────────────

    /// Merges parsed combos into the library and saves it once.
    ///
    /// Combos are validated like hand-created ones; invalid ones are skipped
    /// and reported. `conflict` decides about combos whose keyword is already
    /// used in the library, whether enabled or not, or earlier in the file. If
    /// saving fails nothing changes.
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
        let used_groups: HashSet<Uuid> = parsed.combos.iter().map(|c| c.group_id).collect();
        let old_group_count = library.groups.len();

        let mut combos = Vec::with_capacity(parsed.combos.len());
        for mut combo in parsed.combos {
            match combo.normalize_and_validate() {
                Ok(()) => combos.push(combo),
                Err(e) => {
                    let keyword = &combo.keyword;
                    result.errors.push(format!("Combo '{keyword}': {e}"));
                    result.skipped_count += 1;
                }
            }
        }

        // Positions in `library.combos`. Keywords are in lower case, so that all
        // candidates for `Combo::same_trigger` are found together.
        let mut by_keyword: HashMap<String, Vec<usize>> = HashMap::new();
        let mut ids: HashSet<Uuid> = HashSet::new();
        for (i, combo) in library.combos.iter().enumerate() {
            let same = by_keyword.entry(combo.keyword.to_lowercase()).or_default();
            same.push(i);
            ids.insert(combo.id);
        }
        let mut written: HashSet<usize> = HashSet::new();
        // Keywords that a renamed combo must not get, in lower case.
        let mut taken: HashSet<String> = by_keyword.keys().cloned().collect();
        taken.extend(combos.iter().map(|c| c.keyword.to_lowercase()));

        // Library groups for the group IDs used in the file, filled on demand
        // so that no group is created for combos that end up being skipped.
        let mut group_ids: HashMap<Uuid, Option<Uuid>> = HashMap::new();

        for mut combo in combos {
            let same_keyword = by_keyword
                .get(&combo.keyword.to_lowercase())
                .cloned()
                .unwrap_or_default();
            // Prefer the very same combo if several use the keyword, then one
            // with the same spelling, then one that is enabled.
            let existing = same_keyword
                .iter()
                .copied()
                .filter(|&i| library.combos[i].same_trigger(&combo))
                .min_by_key(|&i| {
                    let other = &library.combos[i];
                    (
                        other.id != combo.id,
                        other.keyword != combo.keyword,
                        !other.enabled,
                    )
                });
            if existing.is_some() && conflict == ConflictResolution::Skip {
                result.skipped_count += 1;
                continue;
            }
            if existing.is_some() && conflict == ConflictResolution::Rename {
                let old = std::mem::take(&mut combo.keyword);
                combo.keyword = unused_keyword(&old, &taken);
                if let Err(e) = combo.validate() {
                    result.errors.push(format!("Combo '{old}': {e}"));
                    result.skipped_count += 1;
                    continue;
                }
                taken.insert(combo.keyword.to_lowercase());
            }

            let group_id = *group_ids.entry(combo.group_id).or_insert_with(|| {
                match parsed.groups.iter().find(|g| g.id == combo.group_id) {
                    Some(group) => find_or_add_group(&mut library, group),
                    None => {
                        let known = library.groups.iter().any(|g| g.id == combo.group_id);
                        known.then_some(combo.group_id)
                    }
                }
            });

            if let (Some(i), ConflictResolution::Overwrite) = (existing, conflict) {
                let old = &library.combos[i];
                let mut combo = Combo {
                    id: old.id,
                    group_id: group_id.unwrap_or(old.group_id),
                    use_count: old.use_count,
                    last_used: old.last_used,
                    created_at: old.created_at,
                    modified_at: now,
                    ..combo
                };
                // The combo that is replaced may have been a switched-off copy.
                let conflict = same_keyword
                    .iter()
                    .map(|&other| &library.combos[other])
                    .find(|other| combo.conflicts_with(other) && !old.conflicts_with(other));
                if let Some(other) = conflict {
                    let error = keyword_in_use(&combo, other);
                    result.errors.push(format!(
                        "Combo '{}' was imported switched off: {error}",
                        combo.name
                    ));
                    combo.enabled = false;
                }
                library.combos[i] = combo;
                // Replacing an entry of this same file does not add another one.
                if written.insert(i) {
                    result.imported_count += 1;
                } else {
                    result.skipped_count += 1;
                }
                continue;
            }

            combo.group_id =
                group_id.unwrap_or_else(|| library.groups[default_group_index(&library)].id);
            if combo.id.is_nil() || ids.contains(&combo.id) {
                combo.id = Uuid::new_v4();
            }
            let i = library.combos.len();
            let same = by_keyword.entry(combo.keyword.to_lowercase()).or_default();
            same.push(i);
            ids.insert(combo.id);
            written.insert(i);
            library.add_combo(combo);
            result.imported_count += 1;
        }

        // Add the groups that were already empty in the file, and put all new ones
        // into the order of the file instead of that of their first use.
        let mut positions: HashMap<Uuid, usize> = HashMap::new();
        for (position, group) in parsed.groups.iter().enumerate() {
            let id = if used_groups.contains(&group.id) {
                group_ids.get(&group.id).copied().flatten()
            } else {
                find_or_add_group(&mut library, group)
            };
            if let Some(id) = id {
                positions.entry(id).or_insert(position);
            }
        }
        library.groups[old_group_count..].sort_by_key(|g| positions.get(&g.id).copied());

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
        repair_library(&mut library);

        let mut switched_off = 0;
        for combo in &mut library.combos {
            if combo.normalize_and_validate().is_err() && combo.enabled {
                combo.enabled = false;
                switched_off += 1;
            }
        }

        self.save_and_use(library)?;
        Ok(switched_off)
    }

    // ── Utility ────────────────────────────────────────────────────

    /// Returns the group that takes combos without a group.
    pub fn default_group(&self) -> &Group {
        &self.library.groups[default_group_index(&self.library)]
    }

    // ── Internal ────────────────────────────────────────────────────

    /// Applies `edit` to a copy of the library and saves it.
    fn change<T>(
        &mut self,
        edit: impl FnOnce(&mut ComboLibrary) -> Result<T, ComboManagerError>,
    ) -> Result<T, ComboManagerError> {
        let mut library = self.library.clone();
        let value = edit(&mut library)?;
        self.save_and_use(library)?;
        Ok(value)
    }

    /// Saves `library` and only then makes it the current one.
    fn save_and_use(&mut self, library: ComboLibrary) -> Result<(), ComboManagerError> {
        self.storage.save(&library)?;
        self.library = library;
        self.has_unsaved_repairs = false;
        self.has_unsaved_uses = false;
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

/// Returns a copy that only has what the user has entered.
fn without_uses(library: &ComboLibrary) -> ComboLibrary {
    let mut library = library.clone();
    for combo in &mut library.combos {
        combo.use_count = 0;
        combo.last_used = None;
    }
    library
}

fn find_combo(library: &mut ComboLibrary, id: Uuid) -> Result<&mut Combo, ComboManagerError> {
    let combo = library.combos.iter_mut().find(|c| c.id == id);
    combo.ok_or(ComboManagerError::ComboNotFound(id))
}

fn find_group(library: &mut ComboLibrary, id: Uuid) -> Result<&mut Group, ComboManagerError> {
    let group = library.groups.iter_mut().find(|g| g.id == id);
    group.ok_or(ComboManagerError::GroupNotFound(id))
}

/// Fails if `combo` would be the second enabled combo for its keyword.
///
/// `before` is the combo as it was before an edit. Old libraries may contain
/// duplicates; a conflict that already existed does not block other edits.
fn check_keyword_is_free(
    library: &ComboLibrary,
    combo: &Combo,
    before: Option<&Combo>,
) -> Result<(), ComboManagerError> {
    let conflict = library.combos.iter().find(|other| {
        combo.conflicts_with(other) && !before.is_some_and(|b| b.conflicts_with(other))
    });
    match conflict {
        Some(other) => Err(ComboManagerError::ValidationMessage(keyword_in_use(
            combo, other,
        ))),
        None => Ok(()),
    }
}

fn keyword_in_use(combo: &Combo, other: &Combo) -> String {
    let keyword = &combo.keyword;
    match other.name.trim() {
        "" => format!("Keyword '{keyword}' is already used by another combo"),
        name => format!("Keyword '{keyword}' is already used by the combo '{name}'"),
    }
}

/// Checks a new name for the group `id`, or for a new group, and returns it trimmed.
fn check_group_name(
    library: &ComboLibrary,
    name: &str,
    id: Option<Uuid>,
) -> Result<String, ComboManagerError> {
    let name = name.trim();
    let length = name.chars().count();
    let error = if name.is_empty() {
        "Group name must not be empty".to_string()
    } else if length > MAX_GROUP_NAME_CHARS {
        format!("Group name must be at most {MAX_GROUP_NAME_CHARS} characters, got {length}")
    } else if let Some(other) = find_group_by_name(library, name, id) {
        format!("A group named '{}' already exists", other.name)
    } else {
        return Ok(name.to_string());
    };
    Err(ComboManagerError::ValidationMessage(error))
}

/// Finds a group by name, leaving out the group `except`.
fn find_group_by_name<'a>(
    library: &'a ComboLibrary,
    name: &str,
    except: Option<Uuid>,
) -> Option<&'a Group> {
    let mut groups = library.groups.iter();
    groups.find(|g| Some(g.id) != except && same_group_name(&g.name, name))
}

/// Repairs what the rest of this module relies on: IDs are unique, there is
/// exactly one default group and every combo belongs to a group. Returns whether
/// anything had to be changed.
///
/// Files up to version 0.6.3 have no default flag; there the default group was
/// the one named "Default".
fn repair_library(library: &mut ComboLibrary) -> bool {
    let before = library.clone();

    let mut seen = HashSet::new();
    library.groups.retain(|g| seen.insert(g.id));

    let groups = &library.groups;
    let default = groups
        .iter()
        .position(|g| g.is_default)
        .or_else(|| groups.iter().position(|g| g.name == DEFAULT_GROUP_NAME))
        .or_else(|| {
            groups
                .iter()
                .position(|g| same_group_name(&g.name, DEFAULT_GROUP_NAME))
        })
        .unwrap_or_else(|| {
            library.add_group(Group::new(DEFAULT_GROUP_NAME));
            library.groups.len() - 1
        });
    for (i, group) in library.groups.iter_mut().enumerate() {
        group.is_default = i == default;
    }

    let default_id = library.groups[default].id;
    let group_ids: HashSet<Uuid> = library.groups.iter().map(|g| g.id).collect();
    let mut seen = HashSet::new();
    for combo in &mut library.combos {
        if !group_ids.contains(&combo.group_id) {
            combo.group_id = default_id;
        }
        if !seen.insert(combo.id) {
            combo.id = Uuid::new_v4();
        }
    }

    *library != before
}

/// Position of the default group. `repair_library` makes sure that there is one.
fn default_group_index(library: &ComboLibrary) -> usize {
    let index = library.groups.iter().position(|g| g.is_default);
    index.unwrap_or(0)
}

/// Returns the ID of the library group with the same name as the imported
/// `group`, adding a copy if there is none. Nameless groups give `None`.
fn find_or_add_group(library: &mut ComboLibrary, group: &Group) -> Option<Uuid> {
    let name: String = group
        .name
        .trim()
        .chars()
        .take(MAX_GROUP_NAME_CHARS)
        .collect();
    let name = name.trim();
    if name.is_empty() {
        return None;
    }
    if let Some(existing) = find_group_by_name(library, name, None) {
        return Some(existing.id);
    }
    if same_group_name(name, DEFAULT_GROUP_NAME) {
        // The default group of this library has been renamed.
        return Some(library.groups[default_group_index(library)].id);
    }
    let mut group = Group {
        name: name.to_string(),
        is_default: false,
        ..group.clone()
    };
    if group.id.is_nil() || library.groups.iter().any(|g| g.id == group.id) {
        group.id = Uuid::new_v4();
    }
    let id = group.id;
    library.groups.push(group);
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

    fn new_combo(
        name: impl Into<String>,
        keyword: impl Into<String>,
        snippet: impl Into<String>,
        group_id: Uuid,
    ) -> ComboBuilder {
        let combo = ComboBuilder::new().name(name).keyword(keyword);
        combo.snippet(snippet).group_id(group_id)
    }

    fn default_group_id(mgr: &ComboManager) -> Uuid {
        mgr.get_all_groups()[0].id
    }

    // ── Uses ─────────────────────────────────────────────────────

    /// A manager with one combo, and its file.
    fn manager_with_file() -> (ComboManager, Uuid, tempfile::TempDir, std::path::PathBuf) {
        let dir = tempdir().unwrap();
        let path = dir.path().join("combos.json");
        let mut mgr = ComboManager::new(ComboStorage::new(path.clone())).unwrap();
        let group = mgr.default_group().id;
        let combo = mgr.create_combo(new_combo("sig", "sig", "Bye", group));
        (mgr, combo.unwrap().id, dir, path)
    }

    fn uses_on_disk(path: &std::path::Path) -> u64 {
        ComboStorage::new(path.into()).load().unwrap().combos[0].use_count
    }

    #[test]
    fn test_uses_are_saved_once() {
        let (mut mgr, id, _dir, path) = manager_with_file();
        mgr.record_use(id);
        mgr.record_use(id);
        let combo = mgr.get_combo(id).unwrap();
        assert_eq!(combo.use_count, 2);
        assert!(combo.last_used.is_some());
        assert_eq!(uses_on_disk(&path), 0);

        mgr.save_uses().unwrap();
        assert_eq!(uses_on_disk(&path), 2);

        // Nothing is new since then, so the file is not written again.
        std::fs::remove_file(&path).unwrap();
        mgr.save_uses().unwrap();
        assert!(!path.exists());
    }

    #[test]
    fn test_uses_are_saved_with_the_next_change() {
        let (mut mgr, id, _dir, path) = manager_with_file();
        mgr.record_use(id);
        mgr.create_group("Work".into(), "".into(), true).unwrap();
        assert_eq!(uses_on_disk(&path), 1);
        std::fs::remove_file(&path).unwrap();
        mgr.save_uses().unwrap();
        assert!(!path.exists());
    }

    #[test]
    fn test_uses_of_a_deleted_combo_are_ignored() {
        let (mut mgr, id, _dir, path) = manager_with_file();
        mgr.delete_combo(id).unwrap();
        std::fs::remove_file(&path).unwrap();
        mgr.record_use(id);
        mgr.save_uses().unwrap();
        assert!(!path.exists());
    }

    #[test]
    fn test_uses_that_cannot_be_saved_are_kept() {
        let (mut mgr, id, _dir, path) = manager_with_file();
        let content = std::fs::read(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        std::fs::create_dir(&path).unwrap();
        mgr.record_use(id);
        assert!(mgr.save_uses().is_err());

        std::fs::remove_dir(&path).unwrap();
        std::fs::write(&path, content).unwrap();
        mgr.save_uses().unwrap();
        assert_eq!(uses_on_disk(&path), 1);
    }

    /// The file may be on a drive that is not available for a moment.
    #[test]
    fn test_uses_that_cannot_be_saved_do_not_prevent_the_next_change() {
        let (mut mgr, id, _dir, path) = manager_with_file();
        let content = std::fs::read(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        std::fs::create_dir(&path).unwrap();
        mgr.record_use(id);
        assert!(mgr.save_uses().is_err());

        std::fs::remove_dir(&path).unwrap();
        std::fs::write(&path, content).unwrap();
        mgr.create_group("Work".into(), "".into(), true).unwrap();
        assert_eq!(uses_on_disk(&path), 1);
    }

    #[test]
    fn test_uses_do_not_allow_replacing_a_file_that_could_not_be_opened() {
        let (mgr, id, _dir, path) = manager_with_file();
        let content = std::fs::read(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        std::fs::create_dir(&path).unwrap();
        let storage = ComboStorage::new(path.clone());
        assert!(storage.load().is_err());
        let mut mgr = ComboManager::with_library(mgr.library, storage);

        std::fs::remove_dir(&path).unwrap();
        std::fs::write(&path, &content).unwrap();
        mgr.record_use(id);
        assert!(mgr.save_uses().is_err());
        assert!(mgr.create_group("Work".into(), "".into(), true).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), content);
    }

    /// For example, by a program that synchronises files between computers.
    #[test]
    fn test_uses_do_not_replace_what_another_program_wrote() {
        let (mut mgr, id, _dir, path) = manager_with_file();
        let mut other = ComboManager::new(ComboStorage::new(path.clone())).unwrap();
        other.create_group("Work".into(), "".into(), true).unwrap();
        let content = std::fs::read_to_string(&path).unwrap();

        mgr.record_use(id);
        mgr.save_uses().unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), content);

        // Nor do they bring back a file that is gone.
        std::fs::remove_file(&path).unwrap();
        mgr.save_uses().unwrap();
        assert!(!path.exists());

        // The user's next change saves them.
        mgr.create_group("Home".into(), "".into(), true).unwrap();
        assert_eq!(uses_on_disk(&path), 1);
    }

    #[test]
    fn test_uses_of_another_instance_do_not_prevent_saving() {
        let (mut mgr, id, _dir, path) = manager_with_file();
        let mut other = ComboManager::new(ComboStorage::new(path.clone())).unwrap();
        other.record_use(id);
        other.save_uses().unwrap();
        mgr.record_use(id);
        mgr.record_use(id);
        mgr.save_uses().unwrap();
        assert_eq!(uses_on_disk(&path), 2);
    }

    #[test]
    fn test_uses_do_not_replace_a_file_of_a_newer_version() {
        let (_, id, _dir, path) = manager_with_file();
        let content = std::fs::read_to_string(&path).unwrap();
        let mut json: serde_json::Value = serde_json::from_str(&content).unwrap();
        json["schemaVersion"] = 99.into();
        json["unknown"] = "keep me".into();
        let content = json.to_string();
        std::fs::write(&path, &content).unwrap();

        let storage = ComboStorage::new(path.clone());
        let library = storage.load().unwrap();
        let mut mgr = ComboManager::with_library(library, storage);
        mgr.record_use(id);
        mgr.save_uses().unwrap();
        assert_eq!(mgr.get_combo(id).unwrap().use_count, 1);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), content);
    }

    #[test]
    fn test_create_combo() {
        let mut mgr = make_manager();
        let gid = default_group_id(&mgr);
        let combo = mgr
            .create_combo(new_combo("Sig", "sig", "Regards", gid))
            .unwrap();
        assert_eq!(combo.keyword, "sig");
        assert_eq!(mgr.get_all_combos().len(), 1);
    }

    #[test]
    fn test_get_combo() {
        let mut mgr = make_manager();
        let gid = default_group_id(&mgr);
        let combo = mgr
            .create_combo(new_combo("Sig", "sig", "Regards", gid))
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
            .create_combo(new_combo("Sig", "sig", "Regards", gid))
            .unwrap();
        let updated = mgr
            .update_combo(
                combo.id,
                ComboChanges {
                    name: Some("Signature".into()),
                    ..Default::default()
                },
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
            .create_combo(new_combo("Sig", "sig", "Regards", gid))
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
            .create_combo(new_combo("Sig", "sig", "Regards", gid))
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
        let g2 = mgr.create_group("Other".into(), "".into(), true).unwrap();
        let combo = mgr
            .create_combo(new_combo("Sig", "sig", "Regards", gid))
            .unwrap();
        mgr.move_combo_to_group(combo.id, g2.id).unwrap();
        assert_eq!(mgr.get_combo(combo.id).unwrap().group_id, g2.id);
    }

    #[test]
    fn test_toggle_combo() {
        let mut mgr = make_manager();
        let gid = default_group_id(&mgr);
        let combo = mgr
            .create_combo(new_combo("Sig", "sig", "Regards", gid))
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
        let group = mgr.create_group("New".into(), "desc".into(), true).unwrap();
        assert_eq!(group.name, "New");
        assert_eq!(mgr.get_all_groups().len(), 2);
    }

    #[test]
    fn test_update_group() {
        let mut mgr = make_manager();
        let gid = default_group_id(&mgr);
        let updated = mgr
            .update_group(gid, Some("Renamed".into()), None, None)
            .unwrap();
        assert_eq!(updated.name, "Renamed");
    }

    #[test]
    fn test_delete_group_moves_combos_to_default() {
        let mut mgr = make_manager();
        let default_gid = default_group_id(&mgr);
        let other = mgr.create_group("Other".into(), "".into(), true).unwrap();
        let combo = mgr
            .create_combo(new_combo("Sig", "sig", "Regards", other.id))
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
        mgr.create_combo(new_combo("Sig", "sig", "Regards", gid))
            .unwrap();
        let state = mgr.toggle_group(gid).unwrap();
        assert!(!state);
        assert!(!mgr.get_group(gid).unwrap().enabled);
        assert!(mgr.toggle_group(gid).unwrap());
    }

    // ── Rules ───────────────────────────────────────────────────

    fn add(mgr: &mut ComboManager, keyword: &str, group_id: Uuid) -> Combo {
        try_add(mgr, keyword, group_id, false).unwrap()
    }

    fn try_add(
        mgr: &mut ComboManager,
        keyword: &str,
        group_id: Uuid,
        case_sensitive: bool,
    ) -> Result<Combo, ComboManagerError> {
        mgr.create_combo(
            new_combo(format!("Name of {keyword}"), keyword, "text", group_id)
                .case_sensitive(case_sensitive),
        )
    }

    fn edit(
        mgr: &mut ComboManager,
        id: Uuid,
        keyword: Option<&str>,
        snippet: Option<&str>,
        enabled: Option<bool>,
    ) -> Result<Combo, ComboManagerError> {
        let (keyword, snippet) = (keyword.map(Into::into), snippet.map(Into::into));
        let changes = ComboChanges {
            keyword,
            snippet,
            enabled,
            ..Default::default()
        };
        mgr.update_combo(id, changes)
    }

    fn active_keywords(mgr: &ComboManager) -> Vec<String> {
        let active = mgr.active_combos().into_iter();
        active.map(|c| c.keyword).collect()
    }

    /// Everything the manager holds, to check that nothing has changed.
    fn state(mgr: &ComboManager) -> (Vec<Group>, Vec<Combo>) {
        (mgr.get_all_groups(), mgr.get_all_combos())
    }

    fn state_on_disk(path: &std::path::Path) -> (Vec<Group>, Vec<Combo>) {
        let library = ComboStorage::new(path.to_path_buf()).load().unwrap();
        (library.groups, library.combos)
    }

    #[test]
    fn test_toggle_group_keeps_the_flag_of_each_combo() {
        let (_tmp, path, mut mgr) = library_with_sig();
        let gid = default_group_id(&mgr);
        let off = add(&mut mgr, "off", gid);
        mgr.toggle_combo(off.id).unwrap();
        let combos = mgr.get_all_combos();

        assert!(!mgr.toggle_group(gid).unwrap());
        assert_eq!(mgr.get_all_combos(), combos);
        assert_eq!(active_keywords(&mgr), Vec::<String>::new());

        assert!(mgr.toggle_group(gid).unwrap());
        assert_eq!(mgr.get_all_combos(), combos);
        assert_eq!(active_keywords(&mgr), ["sig"]);
        assert_eq!(state_on_disk(&path), state(&mgr));
    }

    #[test]
    fn test_combos_in_a_disabled_group_are_not_active() {
        let (_tmp, _path, mut mgr) = library_with_sig();
        let work = mgr.create_group("Work".into(), "".into(), true).unwrap();
        mgr.toggle_group(work.id).unwrap();

        add(&mut mgr, "created", work.id);
        let sig = mgr.get_all_combos()[0].id;
        mgr.move_combo_to_group(sig, work.id).unwrap();
        let mut file_group = Group::new("Work");
        file_group.enabled = true;
        let imported = combo("imported", "text", file_group.id);
        mgr.import(
            parsed(vec![imported], vec![file_group]),
            ConflictResolution::Skip,
        )
        .unwrap();

        assert!(mgr.get_all_combos().iter().all(|c| c.enabled));
        assert_eq!(active_keywords(&mgr), Vec::<String>::new());
        mgr.toggle_group(work.id).unwrap();
        assert_eq!(active_keywords(&mgr), ["sig", "created", "imported"]);
    }

    #[test]
    fn test_deleting_a_disabled_group_does_not_activate_its_combos() {
        let (_tmp, _path, mut mgr) = library_with_sig();
        let work = mgr.create_group("Work".into(), "".into(), true).unwrap();
        add(&mut mgr, "work", work.id);
        mgr.toggle_group(work.id).unwrap();

        mgr.delete_group(work.id).unwrap();

        assert_eq!(mgr.get_all_combos().len(), 2);
        assert_eq!(active_keywords(&mgr), ["sig"]);
    }

    #[test]
    fn test_rejected_update_changes_nothing() {
        let (_tmp, path, mut mgr) = library_with_sig();
        let gid = default_group_id(&mgr);
        add(&mut mgr, "addr", gid);
        let before = state(&mgr);
        let sig = before.1[0].id;

        for (keyword, snippet) in [
            (None, Some("")),
            (Some("x"), Some("new")),
            (Some("a b"), None),
            (Some("ADDR"), Some("new")),
        ] {
            let result = edit(&mut mgr, sig, keyword, snippet, None);
            assert!(result.is_err(), "{keyword:?} {snippet:?}");
            assert_eq!(state(&mgr), before, "{keyword:?} {snippet:?}");
        }
        assert_eq!(state_on_disk(&path), before);
    }

    #[test]
    fn test_no_operation_changes_anything_when_saving_fails() {
        type Operation = fn(&mut ComboManager, Uuid, Uuid) -> Result<(), ComboManagerError>;
        let operations: [(&str, Operation); 12] = [
            ("create_combo", |m, _, g| {
                try_add(m, "new", g, false).map(drop)
            }),
            ("update_combo", |m, c, _| {
                edit(m, c, Some("new"), None, None).map(drop)
            }),
            ("delete_combo", |m, c, _| m.delete_combo(c)),
            ("duplicate_combo", |m, c, _| m.duplicate_combo(c).map(drop)),
            ("move_combo_to_group", |m, c, g| m.move_combo_to_group(c, g)),
            ("toggle_combo", |m, c, _| m.toggle_combo(c).map(drop)),
            ("create_group", |m, _, _| {
                m.create_group("New".into(), "".into(), true).map(drop)
            }),
            ("update_group", |m, _, g| {
                m.update_group(g, Some("New".into()), None, None).map(drop)
            }),
            ("delete_group", |m, _, g| m.delete_group(g)),
            ("toggle_group", |m, _, g| m.toggle_group(g).map(drop)),
            ("set_combos_enabled", |m, c, _| {
                m.set_combos_enabled(&[c], false).map(drop)
            }),
            ("reorder_groups", |m, _, g| {
                m.reorder_groups(&[g, m.default_group().id])
            }),
        ];
        let tmp = tempdir().unwrap();
        let mut mgr = unsaveable_manager(&tmp);
        let work = Group::new("Work");
        mgr.library_mut_for_testing().add_group(work.clone());
        let before = state(&mgr);

        for (name, operation) in operations {
            let result = operation(&mut mgr, before.1[0].id, work.id);
            assert!(
                matches!(result, Err(ComboManagerError::Storage(_))),
                "{name}: {result:?}"
            );
            assert_eq!(state(&mgr), before, "{name}");
        }
    }

    #[test]
    fn test_create_and_update_trim_the_keyword() {
        let (_tmp, _path, mut mgr) = library_with_sig();
        let gid = default_group_id(&mgr);
        let created = add(&mut mgr, " addr\t", gid);
        assert_eq!(created.keyword, "addr");
        let updated = edit(&mut mgr, created.id, Some("\nphone "), None, None).unwrap();
        assert_eq!(updated.keyword, "phone");
        assert_eq!(mgr.get_combo(created.id).unwrap().keyword, "phone");
    }

    #[test]
    fn test_update_changes_the_description_only_if_it_is_given() {
        let (_tmp, path, mut mgr) = library_with_sig();
        let sig = mgr.get_all_combos()[0].id;
        let changes = ComboChanges {
            description: Some("My signature".into()),
            ..Default::default()
        };
        let updated = mgr.update_combo(sig, changes).unwrap();
        assert_eq!(updated.description, "My signature");

        edit(&mut mgr, sig, Some("signature"), None, None).unwrap();
        assert_eq!(mgr.get_combo(sig).unwrap().description, "My signature");
        assert_eq!(state_on_disk(&path), state(&mgr));
    }

    // ── Switching several combos on or off ──────────────────────

    #[test]
    fn test_set_combos_enabled_sets_the_state_instead_of_toggling_it() {
        let (_tmp, path, mut mgr) = library_with_sig();
        let gid = default_group_id(&mgr);
        let off = add(&mut mgr, "off", gid);
        let other = add(&mut mgr, "other", gid);
        mgr.toggle_combo(off.id).unwrap();
        let sig = mgr.get_all_combos()[0].clone();
        let off = mgr.get_combo(off.id).unwrap();

        assert_eq!(
            mgr.set_combos_enabled(&[sig.id, off.id], false).unwrap(),
            []
        );
        assert_eq!(active_keywords(&mgr), ["other"]);
        // This one was switched off already, so it has not been modified.
        assert_eq!(mgr.get_combo(off.id).unwrap(), off);

        let all = [sig.id, off.id, other.id];
        assert_eq!(mgr.set_combos_enabled(&all, true).unwrap(), []);
        assert_eq!(active_keywords(&mgr), ["sig", "off", "other"]);
        assert_eq!(mgr.get_combo(other.id).unwrap(), other);
        assert_eq!(state_on_disk(&path), state(&mgr));
    }

    #[test]
    fn test_combos_that_must_not_be_enabled_are_refused_and_the_others_are_not() {
        let (_tmp, path, mut mgr) = library_with_sig();
        let gid = default_group_id(&mgr);
        let sig = mgr.get_all_combos()[0].id;
        // Both have the keyword of a combo that is enabled or that is enabled
        // earlier in the same call.
        let sig_copy = mgr.duplicate_combo(sig).unwrap().id;
        let addr = add(&mut mgr, "addr", gid).id;
        let addr_copy = mgr.duplicate_combo(addr).unwrap().id;
        mgr.toggle_combo(addr).unwrap();
        // Such a combo can come from a backup.
        let empty = add(&mut mgr, "empty", gid).id;
        mgr.toggle_combo(empty).unwrap();
        let library = mgr.library_mut_for_testing();
        find_combo(library, empty).unwrap().snippet = String::new();

        let all = [sig, sig_copy, addr, addr_copy, empty];
        let refused = mgr.set_combos_enabled(&all, true).unwrap();

        let ids: Vec<Uuid> = refused.iter().map(|r| r.id).collect();
        assert_eq!(ids, [sig_copy, addr_copy, empty]);
        assert_eq!(refused[0].keyword, "sig");
        assert_eq!(
            refused[0].reason,
            "Keyword 'sig' is already used by the combo 'Sig'"
        );
        assert_eq!(active_keywords(&mgr), ["sig", "addr"]);
        assert_eq!(state_on_disk(&path), state(&mgr));
    }

    #[test]
    fn test_set_combos_enabled_with_an_unknown_combo_changes_nothing() {
        let (_tmp, path, mut mgr) = library_with_sig();
        let before = state(&mgr);
        let unknown = Uuid::new_v4();
        let result = mgr.set_combos_enabled(&[before.1[0].id, unknown], false);
        assert!(
            matches!(result, Err(ComboManagerError::ComboNotFound(id)) if id == unknown),
            "{result:?}"
        );
        assert_eq!(state(&mgr), before);
        assert_eq!(state_on_disk(&path), before);
    }

    #[test]
    fn test_set_combos_enabled_without_combos_changes_nothing() {
        let (_tmp, path, mut mgr) = library_with_sig();
        let before = state(&mgr);
        for enabled in [true, false] {
            assert_eq!(mgr.set_combos_enabled(&[], enabled).unwrap(), []);
        }
        assert_eq!(state(&mgr), before);
        assert_eq!(state_on_disk(&path), before);
    }

    /// They get their own state, but do not expand until their group is enabled.
    /// Until then they still occupy the keyword, or enabling the group could fail.
    #[test]
    fn test_set_combos_enabled_in_a_disabled_group() {
        let (_tmp, _path, mut mgr) = library_with_sig();
        let off = mgr.create_group("Off".into(), "".into(), false).unwrap().id;
        let job = add(&mut mgr, "job", off).id;
        let sig = mgr.get_all_combos()[0].id;
        let sig_copy = mgr.duplicate_combo(sig).unwrap().id;
        mgr.move_combo_to_group(sig_copy, off).unwrap();
        mgr.set_combos_enabled(&[job], false).unwrap();

        let refused = mgr.set_combos_enabled(&[job, sig_copy], true).unwrap();
        assert_eq!(refused.len(), 1);
        assert_eq!(refused[0].id, sig_copy);
        assert!(mgr.get_combo(job).unwrap().enabled);
        assert_eq!(active_keywords(&mgr), ["sig"]);
        mgr.toggle_group(off).unwrap();
        assert_eq!(active_keywords(&mgr), ["sig", "job"]);
    }

    // ── Groups ──────────────────────────────────────────────────

    fn group_names(groups: &[Group]) -> Vec<&str> {
        groups.iter().map(|g| g.name.as_str()).collect()
    }

    #[test]
    fn test_reordered_groups_keep_their_order() {
        let (_tmp, path, mut mgr) = library_with_sig();
        let default = default_group_id(&mgr);
        let work = mgr.create_group("Work".into(), "".into(), true).unwrap();
        let home = mgr.create_group("Home".into(), "".into(), true).unwrap();

        mgr.reorder_groups(&[home.id, default, work.id]).unwrap();

        let expected = ["Home", "Default", "Work"];
        assert_eq!(group_names(&mgr.get_all_groups()), expected);
        let restarted = ComboManager::new(ComboStorage::new(path)).unwrap();
        assert_eq!(group_names(&restarted.get_all_groups()), expected);
        // It is still the default group although it is not the first one.
        assert_eq!(restarted.default_group().id, default);
        assert_eq!(restarted.get_all_groups()[0], home);
    }

    /// The user can sort the groups, so an export for another computer and a
    /// backup have to keep that.
    #[test]
    fn test_import_and_restore_keep_the_order_of_the_groups() {
        let names = ["Zoo", "Empty", "Email", "Default", "Work"];
        let groups: Vec<Group> = names.map(Group::new).into();
        // The combos use the groups in another order, and one is not used.
        let combos: Vec<Combo> = [("aa", 4), ("bb", 0), ("cc", 2), ("dd", 0), ("ee", 3)]
            .map(|(keyword, group)| combo(keyword, "text", groups[group].id))
            .into();
        let parsed = ParsedImport {
            combos: combos.clone(),
            groups: groups.clone(),
            skipped_count: 0,
            errors: vec![],
        };

        let (_tmp, path, mut mgr) = library_with_sig();
        mgr.create_group("Work".into(), "".into(), true).unwrap();
        mgr.import(parsed, ConflictResolution::Skip).unwrap();
        let expected = ["Default", "Work", "Zoo", "Empty", "Email"];
        assert_eq!(group_names(&mgr.get_all_groups()), expected);
        assert_eq!(state_on_disk(&path), state(&mgr));

        mgr.replace_library(groups, combos).unwrap();
        assert_eq!(group_names(&mgr.get_all_groups()), names);
        assert_eq!(mgr.default_group().name, "Default");
        assert_eq!(state_on_disk(&path), state(&mgr));
    }

    #[test]
    fn test_reorder_needs_every_group_exactly_once() {
        let (_tmp, path, mut mgr) = library_with_sig();
        let default = default_group_id(&mgr);
        let work = mgr.create_group("Work".into(), "".into(), true).unwrap().id;
        let before = state(&mgr);

        for ids in [
            vec![],
            vec![work],
            vec![work, work],
            vec![work, default, work],
            vec![work, Uuid::new_v4()],
            vec![work, default, Uuid::new_v4()],
        ] {
            let result = mgr.reorder_groups(&ids);
            assert!(
                matches!(result, Err(ComboManagerError::ValidationMessage(_))),
                "{ids:?}: {result:?}"
            );
            assert_eq!(state(&mgr), before, "{ids:?}");
        }
        assert_eq!(state_on_disk(&path), before);
    }

    #[test]
    fn test_group_can_be_created_and_updated_switched_off() {
        let (_tmp, path, mut mgr) = library_with_sig();
        let off = mgr.create_group("Off".into(), "".into(), false).unwrap();
        assert!(!off.enabled);
        add(&mut mgr, "job", off.id);
        assert_eq!(active_keywords(&mgr), ["sig"]);

        let on = mgr.update_group(off.id, None, None, Some(true)).unwrap();
        assert!(on.enabled);
        assert_eq!(active_keywords(&mgr), ["sig", "job"]);

        let changed = mgr.update_group(off.id, None, Some("new".into()), None);
        assert!(changed.unwrap().enabled);
        assert_eq!(state_on_disk(&path), state(&mgr));
    }

    // ── Duplicate keywords ──────────────────────────────────────

    #[test]
    fn test_create_rejects_a_keyword_in_use_and_names_the_other_combo() {
        let (_tmp, _path, mut mgr) = library_with_sig();
        let gid = default_group_id(&mgr);
        for (keyword, case_sensitive) in [("sig", false), ("SIG", false), ("Sig", true)] {
            let error = try_add(&mut mgr, keyword, gid, case_sensitive)
                .map(|c| c.keyword)
                .map_err(|e| e.to_string());
            let expected = format!("Keyword '{keyword}' is already used by the combo 'Sig'");
            assert_eq!(error, Err(expected));
        }
        assert_eq!(mgr.get_all_combos().len(), 1);
    }

    #[test]
    fn test_case_sensitive_combos_may_differ_in_case_only() {
        let (_tmp, _path, mut mgr) = library_with_sig();
        let gid = default_group_id(&mgr);
        assert!(try_add(&mut mgr, "abc", gid, true).is_ok());
        assert!(try_add(&mut mgr, "ABC", gid, true).is_ok());
        assert!(try_add(&mut mgr, "ABC", gid, true).is_err());
        assert!(try_add(&mut mgr, "Abc", gid, false).is_err());
    }

    #[test]
    fn test_keyword_of_a_disabled_combo_is_free() {
        let (_tmp, _path, mut mgr) = library_with_sig();
        let gid = default_group_id(&mgr);
        let old = mgr.get_all_combos()[0].id;
        mgr.toggle_combo(old).unwrap();
        let new = add(&mut mgr, "sig", gid);

        // Now the old one cannot come back until one of them is changed.
        let error = mgr.toggle_combo(old).map_err(|e| e.to_string());
        let expected = "Keyword 'sig' is already used by the combo 'Name of sig'";
        assert_eq!(error, Err(expected.to_string()));
        assert!(edit(&mut mgr, old, None, None, Some(true)).is_err());
        assert!(!mgr.get_combo(old).unwrap().enabled);

        mgr.toggle_combo(new.id).unwrap();
        assert!(mgr.toggle_combo(old).unwrap());
    }

    #[test]
    fn test_an_invalid_combo_cannot_be_switched_on() {
        let (_tmp, _path, mut mgr) = library_with_sig();
        let id = mgr.get_all_combos()[0].id;
        let library = mgr.library_mut_for_testing();
        library.combos[0].keyword = "e".into();
        library.combos[0].enabled = false;

        assert!(mgr.toggle_combo(id).is_err());
        assert!(!mgr.get_combo(id).unwrap().enabled);
    }

    #[test]
    fn test_duplicate_is_created_switched_off() {
        let (_tmp, _path, mut mgr) = library_with_sig();
        let original = mgr.get_all_combos()[0].clone();
        let duplicate = mgr.duplicate_combo(original.id).unwrap();
        assert_eq!(duplicate.keyword, "sig");
        assert!(!duplicate.enabled);
        assert!(mgr.get_combo(original.id).unwrap().enabled);
        assert_eq!(active_keywords(&mgr), ["sig"]);

        // It becomes usable by giving it its own keyword.
        edit(&mut mgr, duplicate.id, Some("sig2"), None, Some(true)).unwrap();
        assert_eq!(active_keywords(&mgr), ["sig", "sig2"]);
    }

    #[test]
    fn test_duplicates_from_an_old_library_stay_editable() {
        let (_tmp, _path, mut mgr) = library_with_sig();
        let gid = default_group_id(&mgr);
        let twin = combo("sig", "twin", gid);
        mgr.library_mut_for_testing().add_combo(twin.clone());

        assert!(edit(&mut mgr, twin.id, None, Some("new"), None).is_ok());
        assert!(edit(&mut mgr, twin.id, Some("sig2"), None, None).is_ok());
        assert!(edit(&mut mgr, twin.id, Some("sig"), None, None).is_err());
    }

    // ── Groups ──────────────────────────────────────────────────

    #[test]
    fn test_group_name_rules() {
        let (_tmp, _path, mut mgr) = library_with_sig();
        let work = mgr.create_group("  Work ".into(), "".into(), true).unwrap();
        assert_eq!(work.name, "Work");
        let home = mgr.create_group("Home".into(), "".into(), true).unwrap();

        let too_long = "x".repeat(201);
        for name in ["", "  \t", "work", " WORK ", "default", too_long.as_str()] {
            let create = mgr.create_group(name.into(), "".into(), true);
            assert!(
                matches!(create, Err(ComboManagerError::ValidationMessage(_))),
                "{name:?}: {create:?}"
            );
            let update = mgr.update_group(home.id, Some(name.into()), None, None);
            assert!(
                matches!(update, Err(ComboManagerError::ValidationMessage(_))),
                "{name:?}: {update:?}"
            );
        }
        assert_eq!(mgr.get_group(home.id).unwrap().name, "Home");

        // A group does not conflict with itself.
        let renamed = mgr.update_group(work.id, Some("WORK ".into()), None, None);
        assert_eq!(renamed.unwrap().name, "WORK");
        assert!(mgr.create_group("x".repeat(200), "".into(), true).is_ok());
    }

    #[test]
    fn test_groups_with_the_same_name_in_an_old_library_stay_editable() {
        let (_tmp, _path, mut mgr) = library_with_sig();
        let twins = [Group::new("Work"), Group::new("Work")];
        for twin in &twins {
            mgr.library_mut_for_testing().add_group(twin.clone());
        }
        // The dialog always sends the name along with the description.
        let updated = mgr
            .update_group(twins[1].id, Some("Work".into()), Some("new".into()), None)
            .unwrap();
        assert_eq!(updated.description, "new");
    }

    /// Opens a library file with groups of the given names and no flags, as
    /// written by version 0.6.3.
    fn open_old_library(names: &[&str]) -> (tempfile::TempDir, std::path::PathBuf, ComboManager) {
        let groups: Vec<serde_json::Value> = names
            .iter()
            .map(|name| serde_json::json!({ "id": Uuid::new_v4(), "name": name }))
            .collect();
        let json = serde_json::json!({
            "version": "1.0", "schemaVersion": 1, "groups": groups, "combos": [],
        });
        let tmp = tempdir().unwrap();
        let path = tmp.path().join("combos.json");
        std::fs::write(&path, json.to_string()).unwrap();
        let mgr = ComboManager::new(ComboStorage::new(path.clone())).unwrap();
        (tmp, path, mgr)
    }

    fn default_groups(mgr: &ComboManager) -> Vec<usize> {
        let groups = mgr.get_all_groups();
        (0..groups.len())
            .filter(|&i| groups[i].is_default)
            .collect()
    }

    #[test]
    fn test_old_library_gets_exactly_one_default_group() {
        for (names, expected_default, expected_count) in [
            (vec!["Default"], 0, 1),
            (vec!["Work", "Default", "Home"], 1, 3),
            (vec!["Work", "Default", "Default"], 1, 3),
            (vec!["default", "Default"], 1, 2),
            (vec!["Work", "DEFAULT"], 1, 2),
            (vec!["Work"], 1, 2),
            (vec![], 0, 1),
        ] {
            let (_tmp, path, mgr) = open_old_library(&names);
            assert_eq!(default_groups(&mgr), [expected_default], "{names:?}");
            assert_eq!(mgr.get_all_groups().len(), expected_count, "{names:?}");
            // The choice is saved and stable.
            assert_eq!(state_on_disk(&path), state(&mgr), "{names:?}");
            let again = ComboManager::new(ComboStorage::new(path)).unwrap();
            assert_eq!(state(&again), state(&mgr), "{names:?}");
        }
    }

    #[test]
    fn test_renamed_default_group_stays_the_default() {
        let (_tmp, path, mut mgr) = library_with_sig();
        let default_id = default_group_id(&mgr);
        mgr.update_group(default_id, Some("General".into()), None, None)
            .unwrap();
        let mut mgr = ComboManager::new(ComboStorage::new(path)).unwrap();
        assert_eq!(mgr.get_all_groups().len(), 1);

        let work = mgr.create_group("Work".into(), "".into(), true).unwrap();
        let in_work = add(&mut mgr, "work", work.id);
        mgr.delete_group(work.id).unwrap();

        assert_eq!(mgr.get_all_groups().len(), 1);
        assert_eq!(mgr.get_combo(in_work.id).unwrap().group_id, default_id);
        assert!(mgr.delete_group(default_id).is_err());
        assert_eq!(mgr.get_all_groups().len(), 1);
    }

    #[test]
    fn test_a_group_that_is_only_called_default_can_be_deleted() {
        let (_tmp, _path, mut mgr) = library_with_sig();
        let default_id = default_group_id(&mgr);
        mgr.update_group(default_id, Some("General".into()), None, None)
            .unwrap();
        let other = mgr.create_group("Default".into(), "".into(), true).unwrap();
        assert!(!other.is_default);
        mgr.delete_group(other.id).unwrap();
        assert_eq!(mgr.get_all_groups().len(), 1);
    }

    #[test]
    fn test_import_never_adds_a_second_default_group() {
        let (_tmp, _path, mut mgr) = library_with_sig();
        let default_id = default_group_id(&mgr);
        let mut general = Group::new("General");
        general.is_default = true;
        let plain = Group::new("default");
        let combos = vec![
            combo("aa", "1", general.id),
            combo("bb", "2", plain.id),
            combo("cc", "3", Uuid::nil()),
        ];
        mgr.import(
            parsed(combos, vec![general, plain]),
            ConflictResolution::Skip,
        )
        .unwrap();

        assert_eq!(default_groups(&mgr), [0]);
        let groups = mgr.get_all_groups();
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[1].name, "General");
        let combos = mgr.get_all_combos();
        assert_eq!(combos[1].group_id, groups[1].id);
        assert_eq!(combos[2].group_id, default_id);
        assert_eq!(combos[3].group_id, default_id);
    }

    #[test]
    fn test_import_uses_the_renamed_default_group_for_default() {
        let (_tmp, _path, mut mgr) = library_with_sig();
        let default_id = default_group_id(&mgr);
        mgr.update_group(default_id, Some("General".into()), None, None)
            .unwrap();
        let file_default = Group::new("Default");
        let combos = vec![combo("aa", "1", file_default.id)];
        mgr.import(parsed(combos, vec![file_default]), ConflictResolution::Skip)
            .unwrap();
        assert_eq!(mgr.get_all_groups().len(), 1);
        assert_eq!(mgr.get_all_combos()[1].group_id, default_id);
    }

    #[test]
    fn test_restore_keeps_the_default_group_of_the_backup() {
        let (_tmp, _path, mut mgr) = library_with_sig();
        let mut general = Group::new("General");
        general.is_default = true;
        let groups = vec![Group::new("Default"), general];
        mgr.replace_library(groups, vec![combo("lost", "text", Uuid::new_v4())])
            .unwrap();
        assert_eq!(default_groups(&mgr), [1]);
        assert_eq!(mgr.get_all_combos()[0].group_id, mgr.get_all_groups()[1].id);
    }

    #[test]
    fn test_opening_a_library_of_version_0_6_3() {
        let tmp = tempdir().unwrap();
        let path = tmp.path().join("combos.json");
        let original = include_str!("../../tests/fixtures/combos-0.6.3.json");
        std::fs::write(&path, original).unwrap();

        let mut mgr = ComboManager::new(ComboStorage::new(path.clone())).unwrap();

        assert_eq!(default_groups(&mgr), [0]);
        assert_eq!(active_keywords(&mgr), ["sig"]);
        let work = mgr.get_all_groups()[1].id;
        mgr.toggle_group(work).unwrap();
        assert_eq!(active_keywords(&mgr), ["sig", "mtg", "agenda"]);
        let copy = std::fs::read_to_string(tmp.path().join("combos.json.v1.bak"));
        assert_eq!(copy.unwrap(), original);
    }

    #[test]
    fn test_combo_of_an_unknown_group_is_moved_to_the_default_group() {
        let (_tmp, path, mut mgr) = library_with_sig();
        let mut library = ComboLibrary::new("1.0");
        library.groups = mgr.get_all_groups();
        library.add_combo(combo("lost", "text", Uuid::new_v4()));
        ComboStorage::new(path.clone()).save(&library).unwrap();

        mgr = ComboManager::new(ComboStorage::new(path)).unwrap();

        assert_eq!(mgr.get_all_combos()[0].group_id, default_group_id(&mgr));
        assert_eq!(active_keywords(&mgr), ["lost"]);
    }

    #[test]
    fn test_new_library_has_a_default_group() {
        let tmp = tempdir().unwrap();
        let mgr = ComboManager::new(ComboStorage::new(tmp.path().join("combos.json"))).unwrap();
        assert_eq!(mgr.get_all_groups(), [mgr.default_group().clone()]);
        assert_eq!(mgr.default_group().name, "Default");
        assert!(mgr.default_group().is_default);
    }

    // ── MT-1110: Memory optimization tests ─────────────────────

    #[test]
    fn test_compact() {
        let mut mgr = make_manager();
        let gid = default_group_id(&mgr);
        for i in 0..10 {
            mgr.create_combo(new_combo(
                format!("Combo {}", i),
                format!("kw{:02}", i),
                format!("Snippet {}", i),
                gid,
            ))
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
        mgr.create_combo(new_combo("Big", "big", "x".repeat(10000), gid))
            .unwrap();
        let after = mgr.memory_usage_estimate();
        assert!(after > before);
    }

    #[test]
    fn test_create_combo_invalid_group() {
        let mut mgr = make_manager();
        let result = mgr.create_combo(new_combo("Sig", "sig", "Regards", Uuid::new_v4()));
        assert!(result.is_err());
    }

    // ── Import and restore ──────────────────────────────────────

    /// A manager with a "Default" group holding "sig" -> "old", and its file.
    fn library_with_sig() -> (tempfile::TempDir, std::path::PathBuf, ComboManager) {
        let tmp = tempdir().expect("tempdir");
        let path = tmp.path().join("combos.json");
        let mut mgr = ComboManager::new(ComboStorage::new(path.clone())).unwrap();
        let gid = default_group_id(&mgr);
        mgr.create_combo(new_combo("Sig", "sig", "old", gid))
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
    fn test_import_conflicts_follow_the_same_rule_as_editing() {
        let sensitive = |keyword: &str| Combo {
            case_sensitive: true,
            ..combo(keyword, "new", Uuid::nil())
        };
        for (conflict, imported, expected) in [
            // "sig" in the library ignores case, so "SIG" is the same keyword.
            (
                ConflictResolution::Skip,
                sensitive("SIG"),
                vec![pair("sig", "old")],
            ),
            (
                ConflictResolution::Overwrite,
                sensitive("SIG"),
                vec![pair("SIG", "new")],
            ),
            (
                ConflictResolution::Rename,
                sensitive("SIG"),
                vec![pair("sig", "old"), pair("SIG2", "new")],
            ),
        ] {
            let (_tmp, _path, mut mgr) = library_with_sig();
            mgr.import(parsed(vec![imported], vec![]), conflict)
                .unwrap();
            assert_eq!(pairs(&mgr), expected, "{conflict:?}");
        }

        // Two case-sensitive keywords may differ in case only.
        let (_tmp, _path, mut mgr) = library_with_sig();
        mgr.library_mut_for_testing().combos[0].case_sensitive = true;
        let import = parsed(vec![sensitive("SIG")], vec![]);
        mgr.import(import, ConflictResolution::Skip).unwrap();
        assert_eq!(pairs(&mgr), vec![pair("sig", "old"), pair("SIG", "new")]);
    }

    #[test]
    fn test_import_overwrite_does_not_enable_a_second_combo_for_a_keyword() {
        let (_tmp, _path, mut mgr) = library_with_sig();
        let first = mgr.get_all_combos()[0].clone();
        let copy = mgr.duplicate_combo(first.id).unwrap();
        // An export from the time when the copy was the enabled one.
        let exported = Combo {
            enabled: true,
            snippet: "new".into(),
            ..copy.clone()
        };

        let result = mgr
            .import(
                parsed(vec![exported], vec![]),
                ConflictResolution::Overwrite,
            )
            .unwrap();

        assert_eq!(result.imported_count, 1);
        assert_eq!(result.errors.len(), 1, "{:?}", result.errors);
        assert!(result.errors[0].contains("switched off"));
        let copy = mgr.get_combo(copy.id).unwrap();
        assert_eq!((copy.snippet.as_str(), copy.enabled), ("new", false));
        assert_eq!(mgr.get_combo(first.id).unwrap(), first);
    }

    #[test]
    fn test_import_and_restore_apply_the_keyword_rules() {
        let with_keyword = |keyword: &str| Combo {
            keyword: keyword.into(),
            ..combo("valid", "text", Uuid::nil())
        };
        let entries = || vec![with_keyword(" addr\n"), with_keyword("a\tb")];

        let (_tmp, _path, mut mgr) = library_with_sig();
        let result = mgr
            .import(parsed(entries(), vec![]), ConflictResolution::Skip)
            .unwrap();
        assert_eq!((result.imported_count, result.skipped_count), (1, 1));
        assert_eq!(pairs(&mgr), vec![pair("sig", "old"), pair("addr", "text")]);

        // A restore keeps everything, but nothing invalid stays switched on.
        assert_eq!(mgr.replace_library(vec![], entries()).unwrap(), 1);
        assert_eq!(
            pairs(&mgr),
            vec![pair("addr", "text"), pair("a\tb", "text")]
        );
        assert_eq!(active_keywords(&mgr), ["addr"]);
    }

    #[test]
    fn test_import_renamed_keyword_must_fit_the_limit() {
        let (_tmp, _path, mut mgr) = library_with_sig();
        let longest = "k".repeat(128);
        let combos = || vec![combo(&longest, "text", Uuid::nil())];
        mgr.import(parsed(combos(), vec![]), ConflictResolution::Skip)
            .unwrap();
        let result = mgr
            .import(parsed(combos(), vec![]), ConflictResolution::Rename)
            .unwrap();
        assert_eq!((result.imported_count, result.skipped_count), (0, 1));
        assert_eq!(result.errors.len(), 1);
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
        let existing = mgr
            .create_group("Email".into(), "mine".into(), true)
            .unwrap();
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
        let mut default = Group::new("Default");
        default.is_default = true;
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
