import { describe, it, expect, vi, beforeEach } from "vitest";
import { act, render, screen, waitFor } from "@testing-library/react";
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
  toggle_combo: () => true,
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
    useComboStore.setState({ combos: [], selectedIds: new Set(), selectedId: null });
    useGroupStore.setState({ groups: [], selectedGroupId: null });
    usePreferencesStore.setState({ preferences: null });
  });

  const comboIds = () => useComboStore.getState().combos.map((c) => c.id);
  const groupIds = () => useGroupStore.getState().groups.map((g) => g.id);

  it("shows problems from the startup", async () => {
    render(<App />);
    expect(await screen.findByText("The combo library could not be read")).toBeInTheDocument();
  });

  it("enables all combos that can be enabled and reports the others", async () => {
    backend.combos = ["aa", "bb", "cc"].map((id) => ({ ...combo(id, "g1"), enabled: false }));
    vi.mocked(invoke).mockImplementation(async (command, args) => {
      if (command === "toggle_combo" && (args as { id: string }).id !== "cc") {
        throw { code: "VALIDATION_ERROR", message: "Keyword 'aa' is already used" };
      }
      return commands[command]();
    });
    render(<App />);
    await waitFor(() => expect(comboIds()).toEqual(["aa", "bb", "cc"]));

    await userEvent.click(screen.getByTestId("combos-menu-trigger"));
    await userEvent.click(await screen.findByRole("menuitem", { name: /Enable All/ }));

    await waitFor(() =>
      expect(useComboStore.getState().combos.map((c) => c.enabled)).toEqual([false, false, true]),
    );
    expect(
      await screen.findByText("2 combos could not be changed. Keyword 'aa' is already used"),
    ).toBeInTheDocument();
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
    const { container } = render(<App />);
    await waitFor(() => expect(comboIds()).toEqual(["first"]));

    await openFromFileMenu("Import...");
    const input = container.querySelector<HTMLInputElement>('input[type="file"]')!;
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
