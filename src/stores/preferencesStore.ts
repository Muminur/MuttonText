// Preferences Store - Zustand state management for user preferences
import { create } from "zustand";
import type { Preferences } from "@/lib/types";
import * as api from "@/lib/tauri";
import { getErrorMessage } from "@/lib/errors";

interface PreferencesState {
  // State
  /** The preferences as last loaded or saved; null until they are known */
  preferences: Preferences | null;
  loading: boolean;
  /** Why the last load failed. Saving now could overwrite unknown preferences. */
  loadError: string | null;
  /** Why the last change failed */
  error: string | null;

  // Actions
  loadPreferences: () => Promise<void>;
  updatePreferences: (prefs: Preferences) => Promise<void>;
  resetPreferences: () => Promise<void>;
  addExcludedApp: (app: string) => Promise<void>;
  removeExcludedApp: (app: string) => Promise<void>;
}

export const usePreferencesStore = create<PreferencesState>((set, get) => {
  /** Runs a change; if it fails, remembers why and passes the error on. */
  const change = async (action: () => Promise<Partial<PreferencesState>>) => {
    set({ error: null });
    try {
      set(await action());
    } catch (error) {
      set({ error: getErrorMessage(error) });
      throw error;
    }
  };

  /** The backend decides what is stored: it trims names and drops duplicates. */
  const withStoredExcludedApps = async () => {
    const excludedApps = await api.getExcludedApps();
    const { preferences } = get();
    return { preferences: preferences && { ...preferences, excludedApps } };
  };

  return {
    preferences: null,
    loading: false,
    loadError: null,
    error: null,

    loadPreferences: async () => {
      set({ loading: true, loadError: null, error: null });
      try {
        const preferences = await api.getPreferences();
        set({ preferences, loading: false });
      } catch (error) {
        set({ loadError: getErrorMessage(error), loading: false });
      }
    },

    updatePreferences: (prefs) =>
      change(async () => {
        await api.updatePreferences(prefs);
        return { preferences: prefs };
      }),

    resetPreferences: () => change(async () => ({ preferences: await api.resetPreferences() })),

    addExcludedApp: (app) =>
      change(async () => {
        await api.addExcludedApp(app);
        return withStoredExcludedApps();
      }),

    removeExcludedApp: (app) =>
      change(async () => {
        await api.removeExcludedApp(app);
        return withStoredExcludedApps();
      }),
  };
});
