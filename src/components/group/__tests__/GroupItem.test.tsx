import { describe, it, expect, vi } from "vitest";
import { fireEvent, render, screen, within } from "@testing-library/react";
import { GroupItem } from "../GroupItem";
import type { Group } from "../../../lib/types";

const group: Group = {
  id: "g1",
  name: "General",
  description: "",
  enabled: true,
  isDefault: false,
  createdAt: "2026-01-01T00:00:00Z",
  modifiedAt: "2026-01-01T00:00:00Z",
};

const actions = { onSelect: vi.fn(), onEdit: vi.fn(), onDelete: vi.fn(), onToggle: vi.fn() };

describe("GroupItem", () => {
  // A row may only contain cells; anything else is lost for a screen reader.
  it("shows the description inside of the cell", () => {
    render(
      <GroupItem
        group={{ ...group, description: "For the office" }}
        comboCount={0}
        isSelected={false}
        rowProps={{}}
        {...actions}
      />,
    );
    const row = screen.getByRole("row");
    expect([...row.children].map((child) => child.getAttribute("role"))).toEqual(["gridcell"]);
    expect(within(row).getByRole("gridcell")).toHaveTextContent("For the office");
  });

  it.each([
    [true, "true"],
    [false, null],
  ])("offers Delete unless it is the default group (%s)", async (isDefault, disabled) => {
    render(
      <GroupItem
        group={{ ...group, isDefault }}
        comboCount={0}
        isSelected={false}
        rowProps={{}}
        {...actions}
      />,
    );
    fireEvent.contextMenu(screen.getByRole("row", { name: /General/ }));
    const item = await screen.findByRole("menuitem", { name: "Delete" });
    expect(item.getAttribute("aria-disabled")).toBe(disabled);
  });
});
