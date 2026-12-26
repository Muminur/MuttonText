import { describe, it, expect, vi } from "vitest";
import { act, render, screen, waitFor } from "@testing-library/react";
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
    expect(screen.getByTestId("group-name-input")).toBeInvalid();
    expect(screen.getByTestId("group-name-input")).toHaveAccessibleDescription(failure.message);
    expect(onClose).not.toHaveBeenCalled();
    expect(onSave).toHaveBeenCalledWith({ name: "Work", description: "", enabled: true });

    await userEvent.type(screen.getByTestId("group-name-input"), "2");
    await userEvent.click(screen.getByTestId("group-save-button"));
    await waitFor(() => expect(onClose).toHaveBeenCalledTimes(1));
    expect(screen.queryByText(failure.message)).not.toBeInTheDocument();
  });

  // The end of saving would close whatever editor has been opened in the meantime.
  it("stays open until saving has ended", async () => {
    let finish: () => void;
    const onSave = () => new Promise<void>((resolve) => (finish = resolve));
    const onClose = vi.fn();
    render(<GroupEditor open onClose={onClose} onSave={onSave} />);
    await userEvent.type(screen.getByTestId("group-name-input"), "Work");
    await userEvent.click(screen.getByTestId("group-save-button"));

    expect(screen.getByRole("button", { name: "Cancel" })).toBeDisabled();
    await userEvent.click(screen.getByRole("button", { name: "Close" }));
    await userEvent.keyboard("{Escape}");
    expect(onClose).not.toHaveBeenCalled();
    await act(async () => finish());
    expect(onClose).toHaveBeenCalledTimes(1);
  });
});
