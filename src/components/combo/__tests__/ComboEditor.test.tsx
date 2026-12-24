import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { ComboEditor } from "../ComboEditor";
import { useGroupStore } from "../../../stores/groupStore";

const group = {
  id: "3f2b8c1e-9d4a-4f6b-8a2e-1c5d7e9f0a1b",
  name: "General",
  description: "",
  enabled: true,
  createdAt: "2026-01-01T00:00:00Z",
  modifiedAt: "2026-01-01T00:00:00Z",
};

// Covers the glue between react-hook-form, @hookform/resolvers and zod.
describe("ComboEditor validation", () => {
  beforeEach(() => {
    useGroupStore.setState({ groups: [group] });
  });

  it("shows schema error messages and does not save invalid input", async () => {
    const user = userEvent.setup();
    const onSave = vi.fn();
    render(<ComboEditor open onSave={onSave} onCancel={vi.fn()} />);

    await user.type(screen.getByLabelText("Keyword *"), "s");
    await user.click(screen.getByRole("button", { name: "Save" }));

    expect(await screen.findByText("Keyword must be at least 2 characters")).toBeInTheDocument();
    expect(screen.getByText("Snippet cannot be empty")).toBeInTheDocument();
    expect(onSave).not.toHaveBeenCalled();
  });

  it("saves valid input", async () => {
    const user = userEvent.setup();
    const onSave = vi.fn();
    render(<ComboEditor open onSave={onSave} onCancel={vi.fn()} />);

    await user.type(screen.getByLabelText("Keyword *"), "sig");
    await user.type(screen.getByLabelText("Snippet *"), "Best regards");
    await user.click(screen.getByRole("button", { name: "Save" }));

    await waitFor(() => expect(onSave).toHaveBeenCalledTimes(1));
    expect(onSave.mock.calls[0][0]).toMatchObject({
      keyword: "sig",
      snippet: "Best regards",
      groupId: group.id,
    });
  });
});
