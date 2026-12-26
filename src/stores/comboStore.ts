// Combo Store - Zustand state management for combos
// This store interfaces with Tauri IPC commands to manage combo data
import { create } from "zustand";
import type { Combo, CreateComboInput, RefusedCombo, UpdateComboInput } from "@/lib/types";
import * as api from "@/lib/tauri";
import { getErrorMessage } from "@/lib/errors";

interface SelectOptions {
  ctrl?: boolean;
  shift?: boolean;
  /** The IDs in the order in which they are shown; `shift` needs them */
  visibleIds?: string[];
}

/** Helper: derive selectedId from selectedIds */
function deriveSelectedId(ids: Set<string>): string | null {
  const arr = Array.from(ids);
  return arr.length > 0 ? arr[0] : null;
}

/** How many combos a message names before it only counts them */
const MAX_NAMED_COMBOS = 5;

function describeRefused(refused: RefusedCombo[]): string {
  const count = refused.length === 1 ? "1 combo" : `${refused.length} combos`;
  const named = refused.slice(0, MAX_NAMED_COMBOS);
  const reasons = named.map(({ keyword, reason }) => `${keyword} (${reason})`).join(", ");
  const rest = refused.length - named.length;
  const more = rest > 0 ? ` and ${rest} more` : "";
  return `${count} could not be enabled: ${reasons}${more}.`;
}

interface ComboState {
  // State
  combos: Combo[];
  selectedIds: Set<string>;
  /** Backward compat: first selected ID or null */
  selectedId: string | null;
  loading: boolean;
  /** Why the combos could not be loaded; shown instead of the list */
  error: string | null;
  /** Why the last action on a combo failed; shown above the list */
  actionError: string | null;
  /** What the user has typed into the search box */
  searchQuery: string;

  // Actions
  loadCombos: () => Promise<void>;
  setActionError: (message: string | null) => void;
  setSearchQuery: (query: string) => void;
  selectCombo: (id: string | null, options?: SelectOptions) => void;
  selectAll: (ids: string[]) => void;
  clearSelection: () => void;
  createCombo: (input: CreateComboInput) => Promise<Combo>;
  updateCombo: (id: string, input: UpdateComboInput) => Promise<Combo>;
  deleteCombo: (id: string) => Promise<void>;
  duplicateCombo: (id: string) => Promise<Combo>;
  moveComboToGroup: (comboId: string, groupId: string) => Promise<void>;
  toggleCombo: (id: string) => Promise<boolean>;
  setCombosEnabled: (ids: string[], enabled: boolean) => Promise<void>;
  getSelectedCombo: () => Combo | undefined;
  getSelectedCombos: () => Combo[];
}

export const useComboStore = create<ComboState>((set, get) => ({
  // Initial state
  combos: [],
  selectedIds: new Set<string>(),
  selectedId: null,
  loading: false,
  error: null,
  actionError: null,
  searchQuery: "",

  // Load all combos from backend
  loadCombos: async () => {
    // A list that is already there stays visible while it is refreshed.
    set((state) => ({ loading: state.combos.length === 0, error: null }));
    try {
      const combos = await api.getAllCombos();
      set({ combos, loading: false });
    } catch (error) {
      set({ error: getErrorMessage(error), loading: false });
    }
  },

  setActionError: (message) => {
    set({ actionError: message });
  },

  setSearchQuery: (query) => {
    set({ searchQuery: query });
  },

  // Select a combo by ID with multi-select support
  selectCombo: (id, options = {}) => {
    if (!id) {
      set({ selectedIds: new Set<string>(), selectedId: null });
      return;
    }

    const { ctrl, shift, visibleIds = [] } = options;
    const state = get();
    const newSelectedIds = new Set(state.selectedIds);

    const lastSelectedId = Array.from(newSelectedIds).pop();
    const lastIndex = lastSelectedId ? visibleIds.indexOf(lastSelectedId) : -1;
    const currentIndex = visibleIds.indexOf(id);

    if (shift && lastIndex !== -1 && currentIndex !== -1) {
      const start = Math.min(lastIndex, currentIndex);
      const end = Math.max(lastIndex, currentIndex);
      visibleIds.slice(start, end + 1).forEach((visibleId) => newSelectedIds.add(visibleId));
    } else if (ctrl) {
      if (newSelectedIds.has(id)) {
        newSelectedIds.delete(id);
      } else {
        newSelectedIds.add(id);
      }
    } else {
      newSelectedIds.clear();
      newSelectedIds.add(id);
    }

    set({ selectedIds: newSelectedIds, selectedId: deriveSelectedId(newSelectedIds) });
  },

  // Select all combos
  selectAll: (ids: string[]) => {
    const newIds = new Set(ids);
    set({ selectedIds: newIds, selectedId: deriveSelectedId(newIds) });
  },

  // Clear all selections
  clearSelection: () => {
    set({ selectedIds: new Set<string>(), selectedId: null });
  },

  // Create a new combo. The dialog that called this shows the error.
  createCombo: async (input) => {
    const newCombo = await api.createCombo(input);
    set((state) => ({
      combos: [...state.combos, newCombo],
    }));
    return newCombo;
  },

  // Update an existing combo. The dialog that called this shows the error.
  updateCombo: async (id, input) => {
    const updatedCombo = await api.updateCombo(id, input);
    set((state) => ({
      combos: state.combos.map((combo) => (combo.id === id ? updatedCombo : combo)),
    }));
    return updatedCombo;
  },

  // Delete a combo
  deleteCombo: async (id) => {
    set({ actionError: null });
    try {
      await api.deleteCombo(id);
      set((state) => {
        const newSelectedIds = new Set(state.selectedIds);
        newSelectedIds.delete(id);
        return {
          combos: state.combos.filter((combo) => combo.id !== id),
          selectedIds: newSelectedIds,
          selectedId: deriveSelectedId(newSelectedIds),
        };
      });
    } catch (error) {
      set({ actionError: getErrorMessage(error) });
      throw error;
    }
  },

  // Duplicate a combo
  duplicateCombo: async (id) => {
    set({ actionError: null });
    try {
      const duplicatedCombo = await api.duplicateCombo(id);
      set((state) => ({
        combos: [...state.combos, duplicatedCombo],
      }));
      return duplicatedCombo;
    } catch (error) {
      set({ actionError: getErrorMessage(error) });
      throw error;
    }
  },

  // Move a combo to a different group
  moveComboToGroup: async (comboId, groupId) => {
    set({ actionError: null });
    try {
      await api.moveComboToGroup(comboId, groupId);
      const updatedCombo = await api.getCombo(comboId);
      if (updatedCombo) {
        set((state) => ({
          combos: state.combos.map((combo) => (combo.id === comboId ? updatedCombo : combo)),
        }));
      }
    } catch (error) {
      set({ actionError: getErrorMessage(error) });
      throw error;
    }
  },

  // Toggle a combo's enabled state
  toggleCombo: async (id) => {
    set({ actionError: null });
    try {
      const newEnabledState = await api.toggleCombo(id);
      set((state) => ({
        combos: state.combos.map((combo) =>
          combo.id === id ? { ...combo, enabled: newEnabledState } : combo,
        ),
      }));
      return newEnabledState;
    } catch (error) {
      set({ actionError: getErrorMessage(error) });
      throw error;
    }
  },

  // Enable or disable several combos; some may have to stay disabled
  setCombosEnabled: async (ids, enabled) => {
    set({ actionError: null });
    try {
      const refused = await api.setCombosEnabled(ids, enabled);
      const changedIds = new Set(ids);
      refused.forEach(({ id }) => changedIds.delete(id));
      set((state) => ({
        combos: state.combos.map((combo) =>
          changedIds.has(combo.id) ? { ...combo, enabled } : combo,
        ),
        actionError: refused.length > 0 ? describeRefused(refused) : null,
      }));
    } catch (error) {
      set({ actionError: getErrorMessage(error) });
      throw error;
    }
  },

  // Get the currently selected combo (backward compatibility)
  getSelectedCombo: () => {
    const state = get();
    const ids = Array.from(state.selectedIds);
    if (ids.length === 0) return undefined;
    return state.combos.find((combo) => combo.id === ids[0]);
  },

  // Get all selected combos
  getSelectedCombos: () => {
    const state = get();
    const selectedIdsArray = Array.from(state.selectedIds);
    return state.combos.filter((combo) => selectedIdsArray.includes(combo.id));
  },
}));
