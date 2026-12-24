import { describe, it, expect, vi } from "vitest";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { GroupEditor } from "../GroupEditor";

describe("GroupEditor", () => {
  it("stays open and says why the group was not saved", async () => {
    const failure = { code: "VALIDATION_ERROR", message: "A group named 'Work' already exists" };
    const onSave = vi.fn().mockRejectedValueOnce(failure).mockResolvedValueOnce(undefined);
    const onClose = vi.fn();
    render(<GroupEditor open onClose={onClose} onSave={onSave} />);

    await userEvent.type(screen.getByTestId("group-name-input"), " Work ");
    await userEvent.click(screen.getByTestId("group-save-button"));

    expect(await screen.findByText(failure.message)).toBeInTheDocument();
    expect(onClose).not.toHaveBeenCalled();
    expect(onSave).toHaveBeenCalledWith({ name: "Work", description: "", enabled: true });

    await userEvent.type(screen.getByTestId("group-name-input"), "2");
    await userEvent.click(screen.getByTestId("group-save-button"));
    await waitFor(() => expect(onClose).toHaveBeenCalledTimes(1));
    expect(screen.queryByText(failure.message)).not.toBeInTheDocument();
  });
});
