// Group Store - Zustand state management for groups
// This store interfaces with Tauri IPC commands to manage group data
import { create } from "zustand";
import type { Group, CreateGroupInput, UpdateGroupInput } from "@/lib/types";
import * as api from "@/lib/tauri";
import { getErrorMessage } from "@/lib/errors";
import { useComboStore } from "./comboStore";

interface GroupState {
  // State
  groups: Group[];
  selectedGroupId: string | null;
  loading: boolean;
  error: string | null;

  // Actions
  loadGroups: () => Promise<void>;
  selectGroup: (id: string | null) => void;
  createGroup: (input: CreateGroupInput) => Promise<Group>;
  updateGroup: (id: string, input: UpdateGroupInput) => Promise<Group>;
  deleteGroup: (id: string) => Promise<void>;
  toggleGroup: (id: string) => Promise<boolean>;
  reorderGroups: (groups: Group[]) => void;
}

/** Shows a message above the combo list, because the sidebar has no place for it. */
const setActionError = (message: string | null) => useComboStore.getState().setActionError(message);

/** Loads everything that an operation on a whole group may have changed. */
const reloadLibrary = () =>
  Promise.all([useGroupStore.getState().loadGroups(), useComboStore.getState().loadCombos()]);

export const useGroupStore = create<GroupState>((set) => ({
  // Initial state
  groups: [],
  selectedGroupId: null,
  loading: false,
  error: null,

  // Load all groups from backend
  loadGroups: async () => {
    set({ loading: true, error: null });
    try {
      const groups = await api.getAllGroups();
      set({ groups, loading: false });
    } catch (error) {
      set({ error: getErrorMessage(error), loading: false });
    }
  },

  // Select a group by ID
  selectGroup: (id) => {
    set({ selectedGroupId: id });
  },

  // Create a new group
  createGroup: async (input) => {
    set({ error: null });
    try {
      const newGroup = await api.createGroup(input);
      set((state) => ({
        groups: [...state.groups, newGroup],
      }));
      return newGroup;
    } catch (error) {
      set({ error: getErrorMessage(error) });
      throw error;
    }
  },

  // Update an existing group
  updateGroup: async (id, input) => {
    set({ error: null });
    try {
      const updatedGroup = await api.updateGroup(id, input);
      set((state) => ({
        groups: state.groups.map((group) => (group.id === id ? updatedGroup : group)),
      }));
      return updatedGroup;
    } catch (error) {
      set({ error: getErrorMessage(error) });
      throw error;
    }
  },

  // Delete a group; its combos move to the default group
  deleteGroup: async (id) => {
    set({ error: null });
    setActionError(null);
    try {
      await api.deleteGroup(id);
      set((state) => ({
        groups: state.groups.filter((group) => group.id !== id),
        selectedGroupId: state.selectedGroupId === id ? null : state.selectedGroupId,
      }));
      await reloadLibrary();
    } catch (error) {
      set({ error: getErrorMessage(error) });
      setActionError(getErrorMessage(error));
      throw error;
    }
  },

  // Toggle a group's enabled state
  toggleGroup: async (id) => {
    set({ error: null });
    setActionError(null);
    try {
      const newEnabledState = await api.toggleGroup(id);
      set((state) => ({
        groups: state.groups.map((group) =>
          group.id === id ? { ...group, enabled: newEnabledState } : group,
        ),
      }));
      await reloadLibrary();
      return newEnabledState;
    } catch (error) {
      set({ error: getErrorMessage(error) });
      setActionError(getErrorMessage(error));
      throw error;
    }
  },

  // Reorder groups (local state update only - persistence can be added later)
  reorderGroups: (groups) => {
    set({ groups });
  },
}));
