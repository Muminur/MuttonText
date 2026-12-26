import { describe, it, expect, vi, beforeEach } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { useComboStore } from "../comboStore";
import type { Combo, CreateComboInput } from "../../lib/types";

const existing = { id: "sig", keyword: "sig", enabled: false } as Combo;
const failure = { code: "VALIDATION_ERROR", message: "Keyword 'sig' is already used" };
const store = () => useComboStore.getState();

describe("comboStore", () => {
  beforeEach(() => {
    vi.mocked(invoke).mockReset();
    useComboStore.setState({ ...useComboStore.getInitialState(), combos: [existing] }, true);
  });

  // `error` replaces the whole list, see ComboList.
  it("leaves the list alone when a dialog has to show the error", async () => {
    vi.mocked(invoke).mockRejectedValue(failure);
    await expect(store().createCombo({} as CreateComboInput)).rejects.toBe(failure);
    await expect(store().updateCombo("sig", {})).rejects.toBe(failure);
    expect(store()).toMatchObject({ error: null, actionError: null, combos: [existing] });
  });

  it("reports failed actions on a combo without replacing the list", async () => {
    vi.mocked(invoke).mockRejectedValue(failure);
    const actions = [
      () => store().toggleCombo("sig"),
      () => store().deleteCombo("sig"),
      () => store().duplicateCombo("sig"),
      () => store().moveComboToGroup("sig", "work"),
    ];
    for (const action of actions) {
      store().setActionError(null);
      await expect(action()).rejects.toBe(failure);
      expect(store()).toMatchObject({ error: null, actionError: failure.message });
    }

    vi.mocked(invoke).mockResolvedValue(true);
    await store().toggleCombo("sig");
    expect(store().actionError).toBeNull();
  });

  it("keeps showing the list while it is reloaded", async () => {
    let finish: (combos: Combo[]) => void = () => {};
    vi.mocked(invoke).mockReturnValue(new Promise((resolve) => (finish = resolve)));
    const reload = store().loadCombos();
    expect(store().loading).toBe(false);
    finish([]);
    await reload;
    expect(store().combos).toEqual([]);

    const load = store().loadCombos();
    expect(store().loading).toBe(true);
    await load;
    expect(store().loading).toBe(false);
  });

  it("reports the reason when loading fails", async () => {
    vi.mocked(invoke).mockRejectedValue(failure);
    await store().loadCombos();
    expect(store()).toMatchObject({ error: failure.message, loading: false });
  });
});
