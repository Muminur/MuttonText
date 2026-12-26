import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { Announcements, DragEndEvent } from "@dnd-kit/core";
import { invoke } from "@tauri-apps/api/core";
import { MainLayout } from "../../common/MainLayout";
import { Sidebar } from "../Sidebar";
import { useComboStore } from "../../../stores/comboStore";
import { useGroupStore } from "../../../stores/groupStore";
import type { Combo, Group } from "../../../lib/types";

let dragEnd: (event: DragEndEvent) => void;
let announcements: Announcements;
vi.mock("@dnd-kit/core", async (importOriginal) => {
  const original = await importOriginal<typeof import("@dnd-kit/core")>();
  return {
    ...original,
    // jsdom has no layout, so nothing can be dragged over anything else.
    DndContext: (props: React.ComponentProps<typeof original.DndContext>) => {
      dragEnd = props.onDragEnd!;
      announcements = props.accessibility!.announcements!;
      return <original.DndContext {...props} />;
    },
  };
});

const time = "2026-01-01T00:00:00Z";
const group = (id: string, name: string, changes: Partial<Group> = {}): Group => ({
  id,
  name,
  description: "",
  enabled: true,
  isDefault: false,
  createdAt: time,
  modifiedAt: time,
  ...changes,
});
const combo = (id: string, groupId: string) => ({ id, keyword: id, groupId }) as Combo;
const failure = { code: "STORAGE_ERROR", message: "combos.json could not be opened" };

let commands: Record<string, () => unknown>;
const row = (name: string | RegExp) => screen.getByRole("row", { name });
const names = () => useGroupStore.getState().groups.map((g) => g.name);

async function renderSidebar() {
  render(<Sidebar />);
  await screen.findByRole("row", { name: /Work/ });
}

describe("Sidebar", () => {
  beforeEach(() => {
    let groups = [
      group("default", "General", { isDefault: true }),
      group("work", "Work"),
      group("off", "Old", { enabled: false }),
    ];
    const combos = [combo("aa", "work"), combo("bb", "work"), combo("cc", "off")];
    commands = {
      get_all_groups: () => groups,
      get_all_combos: () => combos,
      delete_group: () => void (groups = groups.filter((g) => g.id !== "work")),
      reorder_groups: () => undefined,
    };
    vi.mocked(invoke).mockReset();
    vi.mocked(invoke).mockImplementation(async (command) => commands[command]());
    useGroupStore.setState(useGroupStore.getInitialState(), true);
    useComboStore.setState(useComboStore.getInitialState(), true);
  });
  afterEach(() => vi.unstubAllGlobals());

  it("shows how many combos each group has", async () => {
    await renderSidebar();
    expect(row("All Combos, 3 combos")).toBeInTheDocument();
    expect(row("General, 0 combos")).toBeInTheDocument();
    expect(row("Work, 2 combos")).toBeInTheDocument();
    expect(row("Old, 1 combo, disabled")).toBeInTheDocument();
  });

  it("says why the groups could not be loaded", async () => {
    commands.get_all_groups = () => Promise.reject(failure);
    render(<Sidebar />);
    expect(await screen.findByRole("alert")).toHaveTextContent(failure.message);
    commands.get_all_groups = () => [group("work", "Work")];
    await userEvent.click(screen.getByRole("button", { name: "Try again" }));
    expect(await screen.findByRole("row", { name: /Work/ })).toBeInTheDocument();
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  it("asks before a group is deleted and says what happens to its combos", async () => {
    await renderSidebar();
    const user = userEvent.setup();
    fireEvent.contextMenu(row(/Work/));
    await user.click(await screen.findByRole("menuitem", { name: "Delete" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Delete Group" });
    expect(dialog).toHaveAccessibleDescription(
      "Delete the group “Work”? Its 2 combos move to the group “General”.",
    );
    await user.click(screen.getByRole("button", { name: "Cancel" }));
    expect(invoke).not.toHaveBeenCalledWith("delete_group", expect.anything());
    await waitFor(() => expect(row(/Work/)).toHaveFocus());

    await user.keyboard("{Delete}");
    await user.click(await screen.findByRole("button", { name: "Delete" }));
    expect(invoke).toHaveBeenCalledWith("delete_group", { id: "work" });
    await waitFor(() => expect(names()).toEqual(["General", "Old"]));
    await waitFor(() => expect(row(/Old/)).toHaveFocus());
  });

  it("says that the combos of a disabled group are switched off", async () => {
    await renderSidebar();
    act(() => row(/Old/).focus());
    await userEvent.keyboard("{Delete}");
    expect(await screen.findByRole("alertdialog")).toHaveAccessibleDescription(
      "Delete the group “Old”? Its combo moves to the group “General” and is switched off, because this group is disabled.",
    );
  });

  it("works with the keyboard", async () => {
    await renderSidebar();
    const user = userEvent.setup();
    const selected = () => useGroupStore.getState().selectedGroupId;
    await user.tab();
    expect(row(/All Combos/)).toHaveFocus();
    await user.keyboard("{ArrowDown}{ArrowDown}");
    expect(row(/Work/)).toHaveFocus();
    expect(screen.getAllByRole("row").filter((r) => r.tabIndex === 0)).toEqual([row(/Work/)]);

    await user.keyboard(" ");
    expect(selected()).toBe("work");
    expect(row(/Work/)).toHaveAttribute("aria-selected", "true");
    await user.keyboard(" ");
    expect(selected()).toBeNull();

    await user.keyboard("{Enter}");
    expect(await screen.findByRole("dialog", { name: "Edit Group" })).toBeInTheDocument();
    expect(screen.getByLabelText(/Name/)).toHaveValue("Work");
    await user.keyboard("{Escape}");
    await waitFor(() => expect(row(/Work/)).toHaveFocus());

    // The default group cannot be deleted.
    await user.keyboard("{ArrowUp}{Delete}");
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    await user.keyboard("{ArrowUp}{Enter}{ContextMenu}");
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(selected()).toBeNull();
  });

  it("saves the order after dragging", async () => {
    await renderSidebar();
    expect(screen.getByRole("button", { name: "Move Work" })).toBeInTheDocument();
    const drag = (active: string, over: string) =>
      act(async () => dragEnd({ active: { id: active }, over: { id: over } } as DragEndEvent));

    await drag("off", "default");
    expect(invoke).toHaveBeenCalledWith("reorder_groups", { ids: ["off", "default", "work"] });
    expect(names()).toEqual(["Old", "General", "Work"]);
    const saved = useGroupStore.getState().groups;
    commands.get_all_groups = () => saved;

    commands.reorder_groups = () => Promise.reject(failure);
    await drag("off", "work");
    expect(names()).toEqual(["Old", "General", "Work"]);
    expect(useComboStore.getState().actionError).toBe(failure.message);
  });

  it("names the groups for a screen reader while they are dragged", async () => {
    await renderSidebar();
    const event = (active: string, over?: string) =>
      ({ active: { id: active }, over: over ? { id: over } : null }) as DragEndEvent;
    expect(announcements.onDragStart(event("work"))).toBe("Picked up Work, position 2 of 3.");
    expect(announcements.onDragOver(event("work", "off"))).toBe("Work is at position 3 of 3.");
    expect(announcements.onDragEnd(event("work", "off"))).toBe("Work was put at position 3 of 3.");
    expect(announcements.onDragCancel(event("work"))).toBe("Work stays at position 2 of 3.");
  });

  it("counts the combos only when they have changed", async () => {
    let reads = 0;
    const counted = combo("aa", "work");
    Object.defineProperty(counted, "groupId", { get: () => (reads++, "work"), enumerable: true });
    commands.get_all_combos = () => [counted];
    vi.stubGlobal("__TAURI_INTERNALS__", undefined);
    render(<MainLayout>content</MainLayout>);
    await screen.findByRole("row", { name: "Work, 1 combo" });

    reads = 0;
    fireEvent.mouseDown(screen.getByTestId("sidebar-resize-handle"));
    for (const clientX of [260, 270, 280]) fireEvent.mouseMove(document, { clientX });
    expect(screen.getByTestId("sidebar-slot")).toHaveStyle({ width: "280px" });
    act(() => useComboStore.getState().selectCombo("aa"));
    await userEvent.click(row(/Work/));
    expect(reads).toBe(0);
  });
});
