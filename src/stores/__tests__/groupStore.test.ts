import { describe, it, expect, vi, beforeEach } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { useComboStore } from "../comboStore";
import { useGroupStore } from "../groupStore";
import type { Combo, Group } from "../../lib/types";

const time = "2026-01-01T00:00:00Z";
const group = (id: string, enabled = true): Group => ({
  id,
  name: id,
  description: "",
  enabled,
  isDefault: id === "default",
  createdAt: time,
  modifiedAt: time,
});
const combo = (groupId: string, enabled = true): Combo => ({
  id: "sig",
  name: "sig",
  description: "",
  keyword: "sig",
  snippet: "text",
  groupId,
  matchingMode: "strict",
  caseSensitive: false,
  enabled,
  useCount: 0,
  lastUsed: null,
  createdAt: time,
  modifiedAt: time,
});

let backend: { groups: Group[]; combos: Combo[] };

describe("groupStore", () => {
  beforeEach(() => {
    backend = { groups: [group("default"), group("work")], combos: [combo("work")] };
    useGroupStore.setState({ ...backend, selectedGroupId: "work", error: null });
    useComboStore.setState({ combos: backend.combos, error: null });
    vi.mocked(invoke).mockReset();
    vi.mocked(invoke).mockImplementation(async (command) => {
      switch (command) {
        case "get_all_groups":
          return backend.groups;
        case "get_all_combos":
          return backend.combos;
        case "toggle_group":
          backend.groups = [group("default"), group("work", false)];
          return false;
        case "delete_group":
          backend = { groups: [group("default")], combos: [combo("default", false)] };
      }
    });
  });

  it("shows the state of the backend after toggling a group", async () => {
    // Something else that is different in the backend by now.
    backend.combos = [combo("work", false)];
    await expect(useGroupStore.getState().toggleGroup("work")).resolves.toBe(false);
    expect(useGroupStore.getState().groups).toEqual(backend.groups);
    expect(useComboStore.getState().combos).toEqual(backend.combos);
  });

  it("shows where the combos of a deleted group went", async () => {
    await useGroupStore.getState().deleteGroup("work");
    expect(useGroupStore.getState()).toMatchObject({
      groups: backend.groups,
      selectedGroupId: null,
    });
    expect(useComboStore.getState().combos).toEqual([combo("default", false)]);
  });

  it("reports the reason when an operation fails", async () => {
    const failure = { code: "VALIDATION_ERROR", message: "Cannot delete the default group" };
    vi.mocked(invoke).mockRejectedValue(failure);
    await expect(useGroupStore.getState().deleteGroup("default")).rejects.toBe(failure);
    expect(useGroupStore.getState().error).toBe(failure.message);
    expect(useGroupStore.getState().groups).toHaveLength(2);
  });

  it("shows failures of the sidebar actions above the combo list", async () => {
    // The sidebar has no place for them, and the change would silently be undone.
    const failure = { code: "STORAGE_ERROR", message: "combos.json could not be opened" };
    const { deleteGroup, toggleGroup } = useGroupStore.getState();
    for (const action of [deleteGroup, toggleGroup]) {
      useComboStore.setState({ actionError: null });
      vi.mocked(invoke).mockRejectedValueOnce(failure);
      await expect(action("work")).rejects.toBe(failure);
      expect(useComboStore.getState().actionError).toBe(failure.message);
    }
    await toggleGroup("work");
    expect(useComboStore.getState().actionError).toBeNull();
  });
});
