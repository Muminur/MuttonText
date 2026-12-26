import { describe, it, expect, vi } from "vitest";
import { fireEvent, render, screen } from "@testing-library/react";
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

describe("GroupItem", () => {
  it.each([
    [true, "true"],
    [false, null],
  ])("offers Delete unless it is the default group (%s)", async (isDefault, disabled) => {
    render(
      <GroupItem
        group={{ ...group, isDefault }}
        comboCount={0}
        isSelected={false}
        onSelect={vi.fn()}
        onEdit={vi.fn()}
        onDelete={vi.fn()}
        onToggle={vi.fn()}
      />,
    );
    fireEvent.contextMenu(screen.getByTestId("group-item-g1"));
    const item = await screen.findByRole("menuitem", { name: "Delete" });
    expect(item.getAttribute("aria-disabled")).toBe(disabled);
  });
});
