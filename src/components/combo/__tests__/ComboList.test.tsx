import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { invoke } from "@tauri-apps/api/core";
import { ComboList } from "../ComboList";
import { useComboStore } from "../../../stores/comboStore";
import { useGroupStore } from "../../../stores/groupStore";
import type { Combo, Group } from "../../../lib/types";

const time = "2026-01-01T00:00:00Z";
const group = (id: string, enabled: boolean): Group => ({
  id,
  name: `Group ${enabled}`,
  description: "",
  enabled,
  isDefault: enabled,
  createdAt: time,
  modifiedAt: time,
});
const groups = [
  group("3f2b8c1e-9d4a-4f6b-8a2e-1c5d7e9f0a1b", true),
  group("3f2b8c1e-9d4a-4f6b-8a2e-1c5d7e9f0a1c", false),
];
const combo = (keyword: string, groupId: string): Combo => ({
  id: keyword,
  name: `Name ${keyword}`,
  description: "",
  keyword,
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
const failure = { code: "VALIDATION_ERROR", message: "Keyword 'addr' is already used" };
const row = (keyword: string) => screen.getByRole("listitem", { name: new RegExp(keyword) });

describe("ComboList", () => {
  beforeEach(() => {
    // The virtualized list renders nothing without a size.
    vi.spyOn(HTMLElement.prototype, "offsetHeight", "get").mockReturnValue(500);
    vi.spyOn(HTMLElement.prototype, "offsetWidth", "get").mockReturnValue(500);
    useGroupStore.setState({ groups, selectedGroupId: null });
    const combos = [combo("sig", groups[0].id), combo("job", groups[1].id)];
    useComboStore.setState({ ...useComboStore.getInitialState(), combos }, true);
    vi.mocked(invoke).mockReset();
    vi.mocked(invoke).mockImplementation((command) =>
      command === "get_keyword_warning" ? Promise.resolve(null) : Promise.reject(failure),
    );
  });
  afterEach(() => vi.restoreAllMocks());

  it("keeps the editor open with the input when saving is rejected", async () => {
    render(<ComboList />);
    fireEvent.doubleClick(row("sig"));
    const keyword = await screen.findByLabelText("Keyword *");
    await userEvent.clear(keyword);
    await userEvent.type(keyword, "addr");
    await userEvent.click(screen.getByRole("button", { name: "Save" }));

    expect(await screen.findByRole("alert")).toHaveTextContent(failure.message);
    expect(screen.getByLabelText("Keyword *")).toHaveValue("addr");
  });

  it("shows a failed action above the list until it is dismissed", async () => {
    render(<ComboList />);
    await act(() => expect(useComboStore.getState().toggleCombo("sig")).rejects.toBe(failure));

    expect(await screen.findByRole("alert")).toHaveTextContent(failure.message);
    expect(row("sig")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Dismiss" }));
    await waitFor(() => expect(screen.queryByRole("alert")).not.toBeInTheDocument());
  });

  it("shows which combos are inactive because of their group", () => {
    render(<ComboList />);
    expect(row("sig")).not.toHaveClass("opacity-50");
    expect(row("job")).toHaveClass("opacity-50");
    expect(row("job")).toHaveAttribute("title", "Inactive because its group is disabled");
  });
});
