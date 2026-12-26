import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { invoke } from "@tauri-apps/api/core";
import { ComboList } from "../ComboList";
import { ContentArea } from "../../common/ContentArea";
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
const row = (keyword: string) => screen.getByRole("row", { name: new RegExp(keyword) });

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
  afterEach(() => {
    vi.useRealTimers();
    vi.restoreAllMocks();
  });

  it("can try again after the combos could not be loaded", async () => {
    useComboStore.setState({ combos: [], error: "combos.json could not be opened" });
    render(<ComboList />);
    expect(screen.getByRole("alert")).toHaveTextContent("combos.json could not be opened");
    vi.mocked(invoke).mockResolvedValue([combo("sig", groups[0].id)]);
    await userEvent.click(screen.getByRole("button", { name: "Try again" }));
    expect(invoke).toHaveBeenCalledWith("get_all_combos");
    await waitFor(() => expect(row("sig")).toBeInTheDocument());
  });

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

  /** Lets the backend accept a command; everything else still fails. */
  const accept = (accepted: string, answer?: unknown) =>
    vi
      .mocked(invoke)
      .mockImplementation((command) =>
        command === accepted || command === "get_keyword_warning"
          ? Promise.resolve(command === accepted ? answer : null)
          : Promise.reject(failure),
      );
  const selected = () => [...useComboStore.getState().selectedIds].sort();
  const cell = (keyword: string, name: string) =>
    within(row(keyword)).getByRole("checkbox", { name });

  it("switches a combo on and off with the checkbox", async () => {
    accept("toggle_combo", false);
    render(<ComboList />);
    await userEvent.click(cell("sig", "Enabled"));
    expect(invoke).toHaveBeenCalledWith("toggle_combo", { id: "sig" });
    await waitFor(() => expect(cell("sig", "Enabled")).not.toBeChecked());
    // It is not a click on the row.
    expect(selected()).toEqual([]);
    await userEvent.dblClick(cell("sig", "Enabled"));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("says why a combo was not switched on", async () => {
    render(<ComboList />);
    await userEvent.click(cell("sig", "Enabled"));
    expect(await screen.findByRole("alert")).toHaveTextContent(failure.message);
    expect(cell("sig", "Enabled")).toBeChecked();
  });

  it("moves a combo to another group from the context menu", async () => {
    vi.mocked(invoke).mockImplementation(async (command) =>
      command === "get_combo" ? { ...combo("sig", groups[1].id) } : null,
    );
    render(<ComboList />);
    fireEvent.contextMenu(row("sig"));
    const submenu = await screen.findByRole("menuitem", { name: "Move to Group" });
    await userEvent.type(submenu, "{ArrowRight}");
    // It is in this group already.
    expect(await screen.findByRole("menuitem", { name: "Group true" })).toHaveAttribute(
      "aria-disabled",
      "true",
    );
    await userEvent.click(screen.getByRole("menuitem", { name: "Group false" }));

    expect(invoke).toHaveBeenCalledWith("move_combo_to_group", {
      comboId: "sig",
      groupId: groups[1].id,
    });
    await waitFor(() => expect(within(row("sig")).getByText("Group false")).toBeInTheDocument());
  });

  // The style sheet hides columns if the list is narrow, see e2e/specs/visual-smoke.spec.ts.
  it("numbers its columns, so that hidden ones do not change the position of the others", () => {
    render(<ComboList />);
    expect(screen.getByRole("grid")).toHaveAttribute("aria-colcount", "7");
    const indexes = (cells: HTMLElement[]) =>
      cells.map((cell) => cell.ariaColIndex ?? cell.getAttribute("aria-colindex"));
    const all = ["1", "2", "3", "4", "5", "6", "7"];
    expect(indexes(screen.getAllByRole("columnheader"))).toEqual(all);
    expect(indexes(within(row("sig")).getAllByRole("gridcell"))).toEqual(all);
  });

  it("shows a text that may be cut off in a tooltip", () => {
    const long = { ...combo("sig", groups[0].id), description: "For letters", snippet: "a\nb" };
    const inactive = { ...combo("job", groups[1].id), name: "" };
    useComboStore.setState({ combos: [long, inactive] });
    render(<ComboList />);
    for (const text of ["Name sig", "For letters", "sig", "a\nb", "Group true"]) {
      expect(within(row("sig")).getByTitle(text, { normalizer: String })).toBeInTheDocument();
    }
    // It must not hide the tooltip of the row.
    expect(within(row("job")).getByText("job")).toHaveAttribute(
      "title",
      "job\nInactive because its group is disabled",
    );
  });

  describe("selection", () => {
    const all = () => screen.getByRole("checkbox", { name: /elect all/ });

    it("compares with the combos that are shown and not with their number", async () => {
      // Two are selected and two are shown, but they are not the same ones.
      const hidden = [combo("h1", "gone"), combo("h2", "gone")];
      useComboStore.setState({
        combos: [combo("sig", groups[0].id), combo("addr", groups[0].id), ...hidden],
        selectedIds: new Set(["h1", "h2"]),
      });
      useGroupStore.setState({ selectedGroupId: groups[0].id });
      render(<ComboList />);
      expect(all()).not.toBeChecked();

      await userEvent.click(all());
      expect(all()).toBeChecked();
      expect(selected()).toEqual(["addr", "h1", "h2", "sig"]);
      await userEvent.click(all());
      expect(selected()).toEqual(["h1", "h2"]);
    });

    it("extends in the order in which the combos are shown", async () => {
      const combos = ["bb", "cc", "aa"].map((keyword) => combo(keyword, groups[0].id));
      useComboStore.setState({ combos });
      render(<ComboList />);
      const user = userEvent.setup();
      await user.click(row("aa"));
      await user.keyboard("{Shift>}");
      await user.click(row("bb"));
      await user.keyboard("{/Shift}");
      expect(selected()).toEqual(["aa", "bb"]);
    });
  });

  it("keeps the element of a combo when the order changes", async () => {
    render(<ComboList />);
    const [job, sig] = [row("job"), row("sig")];
    expect(job.compareDocumentPosition(sig)).toBe(Node.DOCUMENT_POSITION_FOLLOWING);
    await userEvent.click(screen.getByRole("button", { name: "Name" }));
    expect(screen.getByRole("columnheader", { name: "Name" })).toHaveAttribute(
      "aria-sort",
      "descending",
    );
    expect(row("sig")).toBe(sig);
    expect(row("job")).toBe(job);
  });

  it("filters by the last text that was typed into the search box", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    render(
      <ContentArea>
        <ComboList />
      </ContentArea>,
    );
    const search = screen.getByRole("searchbox", { name: "Search combos" });
    fireEvent.change(search, { target: { value: "sig" } });
    act(() => void vi.advanceTimersByTime(200));
    fireEvent.change(search, { target: { value: "job" } });
    // The first text must not be used although its time is over.
    act(() => void vi.advanceTimersByTime(200));
    expect(screen.getAllByRole("row", { name: /keyword/ })).toHaveLength(2);
    act(() => void vi.advanceTimersByTime(100));
    expect(screen.getAllByRole("row", { name: /keyword/ })).toEqual([row("job")]);
  });

  describe("with the keyboard", () => {
    beforeEach(() => {
      const combos = ["aa", "bb", "cc"].map((keyword) => combo(keyword, groups[0].id));
      useComboStore.setState({ combos });
    });

    it("has one row in the tab order, which the arrow keys move", async () => {
      render(<ComboList />);
      const user = userEvent.setup();
      const inTabOrder = () => ["aa", "bb", "cc"].filter((keyword) => row(keyword).tabIndex === 0);
      expect(inTabOrder()).toEqual(["aa"]);

      act(() => row("aa").focus());
      for (const [key, focused] of [
        ["ArrowDown", "bb"],
        ["End", "cc"],
        ["ArrowDown", "cc"],
        ["ArrowUp", "bb"],
        ["Home", "aa"],
      ]) {
        await user.keyboard(`{${key}}`);
        expect(row(focused)).toHaveFocus();
        expect(inTabOrder()).toEqual([focused]);
      }
      // The controls of this row come next, and not those of the others.
      await user.tab();
      expect(cell("aa", "Select")).toHaveFocus();
      expect(cell("bb", "Select")).toHaveAttribute("tabindex", "-1");
    });

    it("selects with Space and opens the editor with Enter", async () => {
      render(<ComboList />);
      const user = userEvent.setup();
      act(() => row("bb").focus());
      await user.keyboard(" ");
      expect(row("bb")).toHaveAttribute("aria-selected", "true");
      await user.keyboard(" ");
      expect(row("bb")).toHaveAttribute("aria-selected", "false");

      await user.keyboard("{Enter}");
      expect(await screen.findByRole("dialog", { name: "Edit Combo" })).toBeInTheDocument();
      expect(screen.getByLabelText("Keyword *")).toHaveValue("bb");
      await user.keyboard("{Escape}");
      await waitFor(() => expect(row("bb")).toHaveFocus());
    });

    it("asks before Delete removes a combo, and goes on with the next one", async () => {
      accept("delete_combo");
      render(<ComboList />);
      const user = userEvent.setup();
      act(() => row("bb").focus());

      await user.keyboard("{Delete}");
      const dialog = await screen.findByRole("alertdialog", { name: "Delete Combo" });
      expect(dialog).toHaveAccessibleDescription(/Name bb/);
      await user.keyboard("{Escape}");
      expect(invoke).not.toHaveBeenCalled();
      await waitFor(() => expect(row("bb")).toHaveFocus());

      await user.keyboard("{Delete}");
      await user.click(await screen.findByRole("button", { name: "Delete" }));
      expect(invoke).toHaveBeenCalledWith("delete_combo", { id: "bb" });
      await waitFor(() => expect(row("cc")).toHaveFocus());
    });

    it.each(["{ContextMenu}", "{Shift>}{F10}{/Shift}"])("opens the menu with %s", async (keys) => {
      render(<ComboList />);
      const user = userEvent.setup();
      act(() => row("bb").focus());
      await user.keyboard(keys);
      await user.click(await screen.findByRole("menuitem", { name: "Delete" }));
      expect(await screen.findByRole("alertdialog")).toHaveAccessibleDescription(/Name bb/);
      await user.keyboard("{Escape}");
      await waitFor(() => expect(row("bb")).toHaveFocus());
    });
  });
});
