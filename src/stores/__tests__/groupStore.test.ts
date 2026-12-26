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
    expect(useComboStore.getState().actionError).toBe(failure.message);
    // `error` is about loading and shown in the sidebar.
    expect(useGroupStore.getState().error).toBeNull();
    expect(useGroupStore.getState().groups).toHaveLength(2);
  });

  it("leaves it to the dialog to say why a group was not saved", async () => {
    const failure = { code: "VALIDATION_ERROR", message: "A group named 'Work' already exists" };
    vi.mocked(invoke).mockRejectedValue(failure);
    const { createGroup, updateGroup } = useGroupStore.getState();
    const input = { name: "Work", description: "", enabled: true };
    await expect(createGroup(input)).rejects.toBe(failure);
    await expect(updateGroup("default", input)).rejects.toBe(failure);
    expect(useGroupStore.getState().error).toBeNull();
  });

  it("saves the order of the groups", async () => {
    const order = [backend.groups[1], backend.groups[0]];
    const saved = useGroupStore.getState().reorderGroups(order);
    // It does not wait for the backend, or the row would jump back for a moment.
    expect(useGroupStore.getState().groups).toEqual(order);
    await saved;
    expect(invoke).toHaveBeenCalledWith("reorder_groups", { ids: ["work", "default"] });
    expect(useGroupStore.getState().groups).toEqual(order);
  });

  it("shows the old order and the reason if the new one could not be saved", async () => {
    const failure = { code: "STORAGE_ERROR", message: "combos.json could not be written" };
    vi.mocked(invoke).mockRejectedValueOnce(failure);
    const order = [...backend.groups].reverse();
    await expect(useGroupStore.getState().reorderGroups(order)).rejects.toBe(failure);
    expect(useGroupStore.getState().groups).toEqual(backend.groups);
    expect(useComboStore.getState().actionError).toBe(failure.message);
  });

  it("shows the order of the backend after overlapping changes", async () => {
    const [first, work] = backend.groups;
    const other = group("other");
    const third = group("third");
    backend.groups = [first, work, other];
    useGroupStore.setState({ groups: backend.groups });
    let fail: (reason: unknown) => void;
    vi.mocked(invoke).mockReturnValueOnce(new Promise((_, reject) => (fail = reject)));
    const { reorderGroups, createGroup } = useGroupStore.getState();
    const rejected = reorderGroups([other, first, work]);
    // The user goes on before the backend has rejected the first order.
    vi.mocked(invoke).mockResolvedValueOnce(undefined);
    await reorderGroups([other, work, first]);
    vi.mocked(invoke).mockResolvedValueOnce(third);
    await createGroup({ name: "third", description: "", enabled: true });
    backend.groups = [other, work, first, third];

    fail!({ code: "STORAGE_ERROR", message: "disk full" });
    await expect(rejected).rejects.toBeDefined();
    expect(useGroupStore.getState().groups).toEqual(backend.groups);
    expect(useComboStore.getState().actionError).toBe("disk full");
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
