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
});
