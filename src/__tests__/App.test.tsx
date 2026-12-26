import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { invoke } from "@tauri-apps/api/core";
import App from "../App";
import { createDefaultPreferences } from "../lib/utils";
import { useComboStore } from "../stores/comboStore";
import { useGroupStore } from "../stores/groupStore";
import { usePreferencesStore } from "../stores/preferencesStore";
import type { Combo, Group, Preferences } from "../lib/types";

const time = "2026-01-01T00:00:00Z";
const group = (id: string): Group => ({
  id,
  name: id,
  description: "",
  enabled: true,
  isDefault: false,
  createdAt: time,
  modifiedAt: time,
});
const combo = (id: string, groupId: string): Combo => ({
  id,
  name: id,
  description: "",
  keyword: id,
  snippet: "text",
  groupId,
  matchingMode: "strict",
  caseSensitive: false,
  enabled: true,
  useCount: 0,
  lastUsed: null,
  createdAt: time,
  modifiedAt: time,
});

/** What the fake backend stores; import and restore change it. */
let backend: { combos: Combo[]; groups: Group[]; preferences: Preferences };

const commands: Record<string, () => unknown> = {
  get_all_combos: () => backend.combos,
  get_all_groups: () => backend.groups,
  get_preferences: () => backend.preferences,
  check_accessibility: () => true,
  get_startup_warnings: () => ["The combo library could not be read"],
  get_engine_status: () => ({
    status: "running",
    isRunning: true,
    isPaused: false,
    reason: null,
    exclusionsSupported: true,
  }),
  get_keyword_warning: () => null,
  set_combos_enabled: () => [],
  preview_import: () => ({ format: "muttonTextJson", comboCount: 1, groupCount: 1 }),
  import_combos: () => {
    backend.combos = [...backend.combos, combo("imported", "new")];
    backend.groups = [...backend.groups, group("new")];
    return { importedCount: 1, skippedCount: 0, errors: [] };
  },
  list_backups: () => [{ id: "b1", timestamp: time, sizeBytes: 1, comboCount: 1, valid: true }],
  restore_backup: () => {
    backend = {
      combos: [combo("restored", "old")],
      groups: [group("old")],
      preferences: { ...createDefaultPreferences(), excludedApps: ["keepassxc"] },
    };
    return { comboCount: 1, groupCount: 1, preferencesRestored: true, warnings: [] };
  },
};

async function openFromFileMenu(item: string) {
  await userEvent.click(screen.getByTestId("file-menu-trigger"));
  await userEvent.click(await screen.findByRole("menuitem", { name: item }));
}

describe("App", () => {
  beforeEach(() => {
    backend = {
      combos: [combo("first", "g1")],
      groups: [group("g1")],
      preferences: createDefaultPreferences(),
    };
    vi.stubGlobal("matchMedia", () => ({
      matches: false,
      addEventListener: vi.fn(),
      removeEventListener: vi.fn(),
    }));
    vi.mocked(invoke).mockReset();
    vi.mocked(invoke).mockImplementation(async (command) => commands[command]());
    useComboStore.setState(useComboStore.getInitialState(), true);
    useGroupStore.setState(useGroupStore.getInitialState(), true);
    usePreferencesStore.setState(usePreferencesStore.getInitialState(), true);
  });

  afterEach(() => vi.unstubAllGlobals());

  const comboIds = () => useComboStore.getState().combos.map((c) => c.id);
  const groupIds = () => useGroupStore.getState().groups.map((g) => g.id);

  it("shows problems from the startup", async () => {
    render(<App />);
    expect(await screen.findByText("The combo library could not be read")).toBeInTheDocument();
  });

  // The webview would open the file in place of the app.
  it("ignores files and links that are dropped where nothing takes them", async () => {
    const files = { types: ["Files"], files: [], dropEffect: "copy" };
    const link = { types: ["text/uri-list", "text/plain"], files: [], dropEffect: "copy" };
    const text = { types: ["text/plain"], files: [], dropEffect: "copy" };
    /** Whether the webview does with it what it does by itself */
    const isLeftToWebview = (target: Element, dataTransfer: object) =>
      [fireEvent.dragOver, fireEvent.drop].map((fire) => fire(target, { dataTransfer }));

    const { unmount } = render(<App />);
    await screen.findByText("The combo library could not be read");
    const search = screen.getByRole("searchbox");
    expect(isLeftToWebview(document.body, files)).toEqual([false, false]);
    expect(files.dropEffect).toBe("none");
    expect(isLeftToWebview(search, files)).toEqual([false, false]);
    expect(isLeftToWebview(document.body, link)).toEqual([false, false]);
    // Dragging text into a field is part of editing.
    expect(isLeftToWebview(search, link)).toEqual([true, true]);
    expect(isLeftToWebview(search, text)).toEqual([true, true]);

    // The drop zone still takes a file.
    await openFromFileMenu("Import...");
    const zone = await screen.findByText(/Drag and drop a file/);
    const file = new File(["{}"], "combos.json");
    const dropped = { types: ["Files"], files: [file], dropEffect: "copy" };
    fireEvent.dragOver(zone, { dataTransfer: dropped });
    expect(dropped.dropEffect).toBe("copy");
    fireEvent.drop(zone, { dataTransfer: dropped });
    expect(await screen.findByText("combos.json")).toBeInTheDocument();

    unmount();
    expect(isLeftToWebview(document.body, files)).toEqual([true, true]);
  });

  describe("for all combos", () => {
    const enabled = () => useComboStore.getState().combos.map((c) => c.enabled);
    const sent = () =>
      vi.mocked(invoke).mock.calls.filter(([command]) => /enabled|toggle/.test(command));
    async function choose(item: string) {
      await waitFor(() => expect(comboIds()).toEqual(["aa", "bb", "cc"]));
      await userEvent.click(screen.getByRole("button", { name: "Combos" }));
      await userEvent.click(await screen.findByRole("menuitem", { name: item }));
    }

    beforeEach(() => {
      backend.combos = ["aa", "bb", "cc"].map((id) => ({
        ...combo(id, "g1"),
        enabled: id === "bb",
      }));
    });

    it("enables those that can be enabled at once and reports the others", async () => {
      vi.mocked(invoke).mockImplementation(async (command) =>
        command === "set_combos_enabled"
          ? [{ id: "aa", keyword: "aa", reason: "Keyword 'aa' is already used" }]
          : commands[command](),
      );
      render(<App />);
      await choose("Enable All");

      await waitFor(() => expect(enabled()).toEqual([false, true, true]));
      expect(sent()).toEqual([["set_combos_enabled", { ids: ["aa", "cc"], enabled: true }]]);
      expect(
        await screen.findByText(/1 combo could not be enabled.*Keyword 'aa' is already used/),
      ).toBeInTheDocument();
    });

    it("asks before it disables them", async () => {
      backend.combos[2].enabled = true;
      render(<App />);
      await choose("Disable All");
      const dialog = await screen.findByRole("alertdialog", { name: "Disable All Combos" });
      expect(dialog).toHaveAccessibleDescription(/2 combos/);
      await userEvent.click(screen.getByRole("button", { name: "Cancel" }));
      await waitFor(() => expect(screen.getByRole("button", { name: "Combos" })).toHaveFocus());
      expect(sent()).toEqual([]);

      await choose("Disable All");
      await userEvent.click(await screen.findByRole("button", { name: "Disable All" }));
      expect(sent()).toEqual([["set_combos_enabled", { ids: ["bb", "cc"], enabled: false }]]);
      await waitFor(() => expect(enabled()).toEqual([false, false, false]));
    });
  });

  describe("preferences", () => {
    const pressShortcut = () => fireEvent.keyDown(document.body, { key: ",", ctrlKey: true });
    const preferences = () => screen.queryByRole("dialog", { name: "Preferences" });

    it("open with the shortcut, but not on top of another dialog", async () => {
      render(<App />);
      await waitFor(() => expect(comboIds()).toEqual(["first"]));
      await userEvent.click(screen.getByTestId("new-combo-button"));
      expect(await screen.findByRole("dialog", { name: "Create Combo" })).toBeInTheDocument();
      pressShortcut();
      expect(preferences()).not.toBeInTheDocument();

      await userEvent.keyboard("{Escape}");
      await waitFor(() => expect(screen.getByTestId("new-combo-button")).toHaveFocus());
      pressShortcut();
      expect(await screen.findByRole("dialog", { name: "Preferences" })).toBeInTheDocument();
      await userEvent.keyboard("{Escape}");
      await waitFor(() => expect(preferences()).not.toBeInTheDocument());
      await waitFor(() => expect(screen.getByTestId("new-combo-button")).toHaveFocus());
    });

    it("show the updates after 'Check for Updates' and the first tab otherwise", async () => {
      const activeTab = () => screen.findByRole("tab", { selected: true });
      render(<App />);
      await userEvent.click(screen.getByRole("button", { name: "Help" }));
      await userEvent.click(await screen.findByRole("menuitem", { name: "Check for Updates" }));
      expect(await activeTab()).toHaveTextContent("Updates");
      await userEvent.keyboard("{Escape}");
      await waitFor(() => expect(screen.getByRole("button", { name: "Help" })).toHaveFocus());

      await openFromFileMenu("Preferences Ctrl+,");
      expect(await activeTab()).toHaveTextContent("Behavior");
    });
  });

  it("keeps the dialog open when a new combo is rejected", async () => {
    vi.mocked(invoke).mockImplementation(async (command) => {
      if (command === "create_combo") {
        throw { code: "VALIDATION_ERROR", message: "Keyword 'sig' is already used" };
      }
      return commands[command]();
    });
    backend.groups = [group("3f2b8c1e-9d4a-4f6b-8a2e-1c5d7e9f0a1b")];
    render(<App />);
    await waitFor(() => expect(groupIds()).toHaveLength(1));

    await userEvent.click(screen.getByTestId("new-combo-button"));
    await userEvent.type(await screen.findByLabelText("Keyword *"), "sig");
    await userEvent.type(screen.getByLabelText("Snippet *"), "text");
    await userEvent.click(screen.getByRole("button", { name: "Save" }));

    expect(await screen.findByText("Keyword 'sig' is already used")).toBeInTheDocument();
    expect(screen.getByLabelText("Keyword *")).toHaveValue("sig");
    expect(useComboStore.getState().error).toBeNull();
  });

  it("keeps the dialog open when a new group is rejected", async () => {
    vi.mocked(invoke).mockImplementation(async (command) => {
      if (command === "create_group") {
        throw { code: "VALIDATION_ERROR", message: "A group named 'g1' already exists" };
      }
      return commands[command]();
    });
    render(<App />);
    await waitFor(() => expect(groupIds()).toEqual(["g1"]));

    await userEvent.click(screen.getByTestId("add-group-button"));
    await userEvent.type(await screen.findByTestId("group-name-input"), "g1");
    await userEvent.click(screen.getByTestId("group-save-button"));

    expect(await screen.findByText("A group named 'g1' already exists")).toBeInTheDocument();
    expect(screen.getByTestId("group-editor-dialog")).toBeInTheDocument();
  });

  it("shows imported combos and groups without a restart", async () => {
    render(<App />);
    await waitFor(() => expect(comboIds()).toEqual(["first"]));

    await openFromFileMenu("Import...");
    await screen.findByRole("dialog", { name: "Import Combos" });
    const input = document.querySelector<HTMLInputElement>('input[type="file"]')!;
    await userEvent.upload(input, new File(["{}"], "combos.json"));
    await userEvent.click(await screen.findByRole("button", { name: "Import" }));

    await waitFor(() => expect(comboIds()).toEqual(["first", "imported"]));
    await waitFor(() => expect(groupIds()).toEqual(["g1", "new"]));
  });

  it("shows restored combos, groups and preferences without a restart", async () => {
    render(<App />);
    await waitFor(() => expect(comboIds()).toEqual(["first"]));
    act(() => {
      useComboStore.getState().selectCombo("first");
      useGroupStore.getState().selectGroup("g1");
    });

    await openFromFileMenu("Backups...");
    await userEvent.click(await screen.findByTitle("Restore"));
    await userEvent.click(screen.getByText("Restore", { selector: "button" }));

    await waitFor(() => expect(comboIds()).toEqual(["restored"]));
    await waitFor(() => expect(groupIds()).toEqual(["old"]));
    await waitFor(() =>
      expect(usePreferencesStore.getState().preferences?.excludedApps).toEqual(["keepassxc"]),
    );
    // Nothing that no longer exists stays selected; a stale group would hide every combo.
    expect(useComboStore.getState().selectedIds.size).toBe(0);
    expect(useGroupStore.getState().selectedGroupId).toBeNull();
  });
});
