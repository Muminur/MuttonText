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

  describe("setCombosEnabled", () => {
    const enabled = () => store().combos.filter((c) => c.enabled);
    const combos = ["aa", "bb", "cc"].map((id) => ({ id, keyword: id, enabled: false }) as Combo);

    beforeEach(() => useComboStore.setState({ combos }));

    it("sends one command and shows the new state", async () => {
      vi.mocked(invoke).mockResolvedValue([]);
      await store().setCombosEnabled(["aa", "cc"], true);
      expect(vi.mocked(invoke).mock.calls).toEqual([
        ["set_combos_enabled", { ids: ["aa", "cc"], enabled: true }],
      ]);
      expect(enabled().map((c) => c.id)).toEqual(["aa", "cc"]);
      expect(store().actionError).toBeNull();
    });

    it("says which combos could not be enabled and why", async () => {
      const refused = [{ id: "bb", keyword: "bb", reason: "Keyword 'bb' is already used" }];
      vi.mocked(invoke).mockResolvedValue(refused);
      await store().setCombosEnabled(["aa", "bb"], true);
      expect(enabled().map((c) => c.id)).toEqual(["aa"]);
      expect(store().actionError).toBe(
        "1 combo could not be enabled: bb (Keyword 'bb' is already used).",
      );
    });

    it("does not list hundreds of combos", async () => {
      const refused = Array.from({ length: 8 }, (_, i) => ({
        id: `${i}`,
        keyword: `k${i}`,
        reason: "in use",
      }));
      vi.mocked(invoke).mockResolvedValue(refused);
      await store().setCombosEnabled(["aa"], true);
      expect(store().actionError).toMatch(/^8 combos could not be enabled: k0 \(in use\), /);
      expect(store().actionError).toMatch(/k4 \(in use\) and 3 more\.$/);
    });

    it("changes nothing and reports the reason if the command fails", async () => {
      vi.mocked(invoke).mockRejectedValue(failure);
      await expect(store().setCombosEnabled(["aa"], true)).rejects.toBe(failure);
      expect(store()).toMatchObject({ combos, actionError: failure.message });
    });
  });

  describe("selection", () => {
    const visibleIds = ["cc", "aa", "bb"];
    const selected = () => [...store().selectedIds].sort();

    beforeEach(() => {
      const combos = ["aa", "bb", "cc", "hidden"].map((id) => ({ id }) as Combo);
      useComboStore.setState({ combos });
    });

    it("extends to a range in the order in which the combos are shown", () => {
      store().selectCombo("cc");
      store().selectCombo("aa", { shift: true, visibleIds });
      expect(selected()).toEqual(["aa", "cc"]);
    });

    it("starts anew if the last selected combo is not shown any more", () => {
      store().selectCombo("hidden");
      store().selectCombo("aa", { shift: true, visibleIds });
      expect(selected()).toEqual(["aa"]);
    });
  });
});
