import { describe, it, expect, vi, beforeEach } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { openUrl } from "@tauri-apps/plugin-opener";
import * as api from "../tauri";
import type { CreateComboInput, Preferences, VersionInfo } from "../types";

vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: vi.fn() }));

const combo: CreateComboInput = {
  name: "Signature",
  description: "For mails",
  keyword: "sig",
  snippet: "Best regards",
  groupId: "g1",
  matchingMode: "loose",
  caseSensitive: true,
  enabled: false,
};
const group = { name: "Work", description: "For work", enabled: false };
const preferences = { enabled: true } as Preferences;
const latest: VersionInfo = {
  version: "1.0.0",
  releaseUrl: "url",
  releaseNotes: "notes",
  publishedAt: "date",
};

type Arguments = Record<string, unknown>;

/**
 * Every wrapper with the command and the arguments it has to send. That the
 * backend has such a command is checked in src-tauri/src/commands/contract_tests.rs.
 */
const wrappers: Record<string, [call: () => Promise<unknown>, command: string, args?: Arguments]> =
  {
    getAllCombos: [() => api.getAllCombos(), "get_all_combos"],
    getCombo: [() => api.getCombo("c1"), "get_combo", { id: "c1" }],
    createCombo: [() => api.createCombo(combo), "create_combo", { ...combo }],
    updateCombo: [() => api.updateCombo("c1", combo), "update_combo", { id: "c1", ...combo }],
    deleteCombo: [() => api.deleteCombo("c1"), "delete_combo", { id: "c1" }],
    duplicateCombo: [() => api.duplicateCombo("c1"), "duplicate_combo", { id: "c1" }],
    moveComboToGroup: [
      () => api.moveComboToGroup("c1", "g1"),
      "move_combo_to_group",
      { comboId: "c1", groupId: "g1" },
    ],
    toggleCombo: [() => api.toggleCombo("c1"), "toggle_combo", { id: "c1" }],
    setCombosEnabled: [
      () => api.setCombosEnabled(["c1", "c2"], true),
      "set_combos_enabled",
      { ids: ["c1", "c2"], enabled: true },
    ],
    getKeywordWarning: [
      () => api.getKeywordWarning("sig"),
      "get_keyword_warning",
      { keyword: "sig" },
    ],
    getAllGroups: [() => api.getAllGroups(), "get_all_groups"],
    createGroup: [() => api.createGroup(group), "create_group", { ...group }],
    updateGroup: [() => api.updateGroup("g1", group), "update_group", { id: "g1", ...group }],
    deleteGroup: [() => api.deleteGroup("g1"), "delete_group", { id: "g1" }],
    toggleGroup: [() => api.toggleGroup("g1"), "toggle_group", { id: "g1" }],
    reorderGroups: [() => api.reorderGroups(["g2", "g1"]), "reorder_groups", { ids: ["g2", "g1"] }],
    searchCombos: [() => api.searchCombos("sig"), "search_combos", { query: "sig" }],
    closePicker: [() => api.closePicker(), "close_picker_window"],
    getStartupWarnings: [() => api.getStartupWarnings(), "get_startup_warnings"],
    getEngineStatus: [() => api.getEngineStatus(), "get_engine_status"],
    checkAccessibility: [() => api.checkAccessibility(), "check_accessibility"],
    requestAccessibility: [() => api.requestAccessibility(), "request_accessibility"],
    getPreferences: [() => api.getPreferences(), "get_preferences"],
    updatePreferences: [
      () => api.updatePreferences(preferences),
      "update_preferences",
      { preferences },
    ],
    resetPreferences: [() => api.resetPreferences(), "reset_preferences"],
    getExcludedApps: [() => api.getExcludedApps(), "get_excluded_apps"],
    addExcludedApp: [() => api.addExcludedApp("code"), "add_excluded_app", { app: "code" }],
    removeExcludedApp: [
      () => api.removeExcludedApp("code"),
      "remove_excluded_app",
      { app: "code" },
    ],
    importCombos: [
      () => api.importCombos("{}", "beeftextJson", "rename"),
      "import_combos",
      { content: "{}", format: "beeftextJson", conflictResolution: "rename" },
    ],
    previewImport: [() => api.previewImport("{}"), "preview_import", { content: "{}" }],
    exportCombosToFile: [
      () => api.exportCombosToFile("cheatsheetCsv"),
      "export_combos_to_file",
      { format: "cheatsheetCsv" },
    ],
    createBackup: [() => api.createBackup(), "create_backup"],
    restoreBackup: [() => api.restoreBackup("b1"), "restore_backup", { backupId: "b1" }],
    listBackups: [() => api.listBackups(), "list_backups"],
    deleteBackup: [() => api.deleteBackup("b1"), "delete_backup", { backupId: "b1" }],
    checkForUpdates: [() => api.checkForUpdates(latest), "check_for_updates", { latest }],
    skipUpdateVersion: [
      () => api.skipUpdateVersion("1.0.0"),
      "skip_update_version",
      { version: "1.0.0" },
    ],
  };

describe("the IPC wrappers", () => {
  beforeEach(() => {
    vi.mocked(invoke).mockReset();
  });

  it.each(Object.entries(wrappers))("%s sends its command", async (_, [call, command, args]) => {
    const answer = { from: "the backend" };
    vi.mocked(invoke).mockResolvedValue(answer);

    await expect(call()).resolves.toBe(answer);

    // toEqual would treat a field that is missing like one that is undefined
    expect(vi.mocked(invoke).mock.calls).toStrictEqual([args ? [command, args] : [command]]);
  });

  it("are all listed above", () => {
    // openReleaseUrl uses a plugin and not a command of the app.
    expect([...Object.keys(wrappers), "openReleaseUrl"].sort()).toEqual(Object.keys(api).sort());
  });

  it("are the only place that sends commands", () => {
    const files = import.meta.glob<string>("/src/**/*.{ts,tsx}", {
      query: "?raw",
      import: "default",
      eager: true,
    });
    const senders = Object.entries(files)
      .filter(([path, source]) => !path.includes("__tests__") && /\binvoke\b/.test(source))
      .map(([path]) => path);
    expect(senders.sort()).toEqual(["/src/lib/tauri.ts", "/src/test-setup.ts"]);
  });
});

describe("openReleaseUrl", () => {
  const folder = "https://github.com/Muminur/MuttonText/releases/";

  beforeEach(() => {
    vi.mocked(openUrl).mockReset();
  });

  // Tauri compares the address with the capability as it is written, so it has to be
  // passed on in the form in which the browser reads it.
  it.each([
    [`${folder}tag/v0.7.1`, "tag/v0.7.1"],
    [
      `${folder}download/v0.7.1/MuttonText_0.7.1_amd64.AppImage`,
      "download/v0.7.1/MuttonText_0.7.1_amd64.AppImage",
    ],
    ["https://GitHub.com:443/Muminur/MuttonText/releases/tag/v1", "tag/v1"],
    [`${folder}tag/../tag/%2e/v1`, "tag/v1"],
    // This is still GitHub: the host ends at the first slash.
    [`${folder}@evil.com`, "@evil.com"],
  ])("opens %s", async (url, opened) => {
    await api.openReleaseUrl(url);
    expect(vi.mocked(openUrl).mock.calls).toEqual([[folder + opened]]);
  });

  it.each([
    "https://github.com/",
    "https://github.com/Muminur/MuttonText/releases",
    "https://github.com/Muminur/MuttonText/releases-of-somebody-else/x",
    "https://github.com/evil/repo/releases/tag/v1",
    "https://github.com/evil/Muminur/MuttonText/releases/tag/v1",
    // The path leads out of the folder.
    `${folder}../../../evil/repo`,
    `${folder}tag/v1/../../../../../evil/repo`,
    `${folder}%2e%2e/%2E%2E/.%2e/evil/repo`,
    `${folder}..\\..\\..\\evil\\repo`,
    `${folder}.\t./.\n./../evil/repo`,
    // Another host, or a name and a password for GitHub
    "https://github.com@evil.com/Muminur/MuttonText/releases/x",
    "https://github.com%2f@evil.com/Muminur/MuttonText/releases/x",
    "https://user:password@github.com/Muminur/MuttonText/releases/x",
    "https://github.com.evil.com/Muminur/MuttonText/releases/x",
    "https://evil.com/https://github.com/Muminur/MuttonText/releases/x",
    "https://github.com./Muminur/MuttonText/releases/x",
    "https://github.com:8443/Muminur/MuttonText/releases/x",
    // Another kind of address
    "http://github.com/Muminur/MuttonText/releases/x",
    "file:///C:/Windows/System32/calc.exe",
    "javascript:alert(1)//https://github.com/Muminur/MuttonText/releases/",
    "//github.com/Muminur/MuttonText/releases/x",
    "",
  ])("does not open %j", async (url) => {
    await expect(api.openReleaseUrl(url)).rejects.toThrow("not a release of MuttonText");
    expect(openUrl).not.toHaveBeenCalled();
  });
});
