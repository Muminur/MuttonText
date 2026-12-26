import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { invoke } from "@tauri-apps/api/core";
import { ExportDialog } from "../ExportDialog";

describe("ExportDialog", () => {
  beforeEach(() => {
    vi.mocked(invoke).mockReset();
  });

  it("shows the message of a backend error", async () => {
    vi.mocked(invoke).mockRejectedValue({ code: "EXPORT_ERROR", message: "Serialization failed" });
    render(<ExportDialog isOpen onClose={vi.fn()} />);

    await userEvent.click(screen.getByRole("button", { name: "Export" }));

    expect(await screen.findByText("Serialization failed")).toBeInTheDocument();
  });

  it("says which CSV file is safe to open in a spreadsheet", () => {
    // Only the cheatsheet escapes text that a spreadsheet would run as a formula.
    render(<ExportDialog isOpen onClose={vi.fn()} />);

    const textExpander = screen.getByRole("radio", { name: /TextExpander CSV/ });
    expect(textExpander).toHaveAccessibleName(/do not open it in a spreadsheet/i);
    const cheatsheet = screen.getByRole("radio", { name: /Cheatsheet CSV/ });
    expect(cheatsheet).toHaveAccessibleName(/cannot be imported again/i);
  });
});
