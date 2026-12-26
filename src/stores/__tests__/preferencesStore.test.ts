import { describe, it, expect, vi, beforeEach } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { createDefaultPreferences } from "../../lib/utils";
import { usePreferencesStore } from "../preferencesStore";
import type { Preferences } from "../../lib/types";

const saved: Preferences = { ...createDefaultPreferences(), maxBackups: 50, theme: "dark" };
const failure = { code: "STORAGE_ERROR", message: "disk full" };
const store = () => usePreferencesStore.getState();

describe("preferencesStore", () => {
  beforeEach(() => {
    vi.mocked(invoke).mockReset();
    usePreferencesStore.setState(usePreferencesStore.getInitialState(), true);
  });

  it("does not invent preferences when loading fails", async () => {
    vi.mocked(invoke).mockRejectedValue(failure);
    await store().loadPreferences();
    expect(store()).toMatchObject({ preferences: null, loading: false, loadError: "disk full" });
  });

  it("keeps the known preferences when reloading fails, until a load works", async () => {
    vi.mocked(invoke).mockResolvedValueOnce(saved).mockRejectedValueOnce(failure);
    await store().loadPreferences();
    await store().loadPreferences();
    expect(store()).toMatchObject({ preferences: saved, loadError: "disk full" });

    vi.mocked(invoke).mockResolvedValueOnce(saved);
    await store().loadPreferences();
    expect(store().loadError).toBeNull();
  });

  it("stores what a reset returns", async () => {
    usePreferencesStore.setState({ preferences: saved });
    vi.mocked(invoke).mockResolvedValue(createDefaultPreferences());
    await store().resetPreferences();
    expect(invoke).toHaveBeenCalledWith("reset_preferences");
    expect(store().preferences).toEqual(createDefaultPreferences());
  });

  it("reports the reason when saving or resetting fails", async () => {
    usePreferencesStore.setState({ preferences: saved });
    vi.mocked(invoke).mockRejectedValue(failure);

    await expect(store().updatePreferences(createDefaultPreferences())).rejects.toBe(failure);
    expect(store()).toMatchObject({ preferences: saved, error: "disk full" });

    usePreferencesStore.setState({ error: null });
    await expect(store().resetPreferences()).rejects.toBe(failure);
    expect(store()).toMatchObject({ preferences: saved, error: "disk full" });
  });

  it("shows excluded apps as the backend has stored them", async () => {
    usePreferencesStore.setState({ preferences: saved });
    let apps = ["KeePass"];
    vi.mocked(invoke).mockImplementation(async (command) =>
      command === "get_excluded_apps" ? apps : undefined,
    );
    await store().addExcludedApp(" KeePass ");
    expect(store().preferences?.excludedApps).toEqual(["KeePass"]);

    apps = [];
    await store().removeExcludedApp("keepass");
    expect(store().preferences?.excludedApps).toEqual([]);
  });
});
