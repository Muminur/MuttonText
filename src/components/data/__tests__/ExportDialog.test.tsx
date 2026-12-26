import { describe, it, expect, vi, beforeEach } from "vitest";
import { act, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { invoke } from "@tauri-apps/api/core";
import { ExportDialog } from "../ExportDialog";

describe("ExportDialog", () => {
  beforeEach(() => {
    vi.mocked(invoke).mockReset();
  });

  it("says where the exported file is", async () => {
    vi.mocked(invoke).mockResolvedValue("/home/me/Downloads/muttontext-export.csv");
    const onClose = vi.fn();
    render(<ExportDialog isOpen onClose={onClose} />);

    await userEvent.click(screen.getByRole("radio", { name: /Cheatsheet CSV/ }));
    await userEvent.click(screen.getByRole("button", { name: "Export" }));

    expect(await screen.findByRole("status")).toHaveTextContent(
      "Saved to /home/me/Downloads/muttontext-export.csv",
    );
    expect(invoke).toHaveBeenCalledWith("export_combos_to_file", { format: "cheatsheetCsv" });
    await userEvent.click(screen.getByRole("button", { name: "Done" }));
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  // Otherwise it would show this file when it is opened the next time.
  it("stays open until the file is written", async () => {
    let finish: (path: string) => void;
    vi.mocked(invoke).mockReturnValue(new Promise((resolve) => (finish = resolve)));
    const onClose = vi.fn();
    render(<ExportDialog isOpen onClose={onClose} />);
    await userEvent.click(screen.getByRole("button", { name: "Export" }));

    expect(screen.getByRole("button", { name: "Cancel" })).toBeDisabled();
    await userEvent.click(screen.getByRole("button", { name: "Close" }));
    await userEvent.keyboard("{Escape}");
    expect(onClose).not.toHaveBeenCalled();
    await act(async () => finish("export.json"));
    expect(screen.getByRole("status")).toHaveTextContent("Saved to export.json");
    await userEvent.keyboard("{Escape}");
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("is a dialog that Escape closes and that keeps the focus", async () => {
    const onClose = vi.fn();
    render(
      <>
        <button>outside</button>
        <ExportDialog isOpen onClose={onClose} />
      </>,
    );
    const dialog = screen.getByRole("dialog", { name: "Export Combos" });
    expect(dialog).toHaveAccessibleDescription(/file/);
    for (let i = 0; i < 8; i++) {
      await userEvent.tab();
      expect(dialog).toContainElement(document.activeElement as HTMLElement);
    }
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(onClose).toHaveBeenCalledTimes(1));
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
