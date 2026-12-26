import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, screen, waitFor } from "@testing-library/react";
import { invoke } from "@tauri-apps/api/core";
import { createDefaultPreferences } from "@/lib/utils";
import type { EngineStatus } from "@/lib/types";
import { AdvancedTab } from "../AdvancedTab";

const status = (exclusionsSupported: boolean): EngineStatus => ({
  status: "running",
  isRunning: true,
  isPaused: false,
  reason: null,
  exclusionsSupported,
});
const works = "Combos will not expand in these applications.";
const note = /not available on this system/;

describe("AdvancedTab", () => {
  beforeEach(() => {
    vi.mocked(invoke).mockReset();
  });

  const renderTab = () =>
    render(<AdvancedTab preferences={createDefaultPreferences()} onChange={vi.fn()} />);

  it("says so if applications cannot be excluded on this system", async () => {
    vi.mocked(invoke).mockResolvedValue(status(false));
    renderTab();
    expect(await screen.findByText(note)).toBeInTheDocument();
    expect(screen.queryByText(works)).not.toBeInTheDocument();
    // Whoever cannot see the text above the field has to know it as well.
    const field = screen.getByRole("textbox", { name: "Excluded applications" });
    expect(field).toHaveAccessibleDescription(note);
    expect(invoke).toHaveBeenCalledWith("get_engine_status");
  });

  it("says nothing about it otherwise", async () => {
    vi.mocked(invoke).mockResolvedValue(status(true));
    const { unmount } = renderTab();
    await waitFor(() => expect(invoke).toHaveBeenCalled());
    expect(await screen.findByText(works)).toBeInTheDocument();
    expect(screen.queryByText(note)).not.toBeInTheDocument();
    unmount();

    const log = vi.spyOn(console, "error").mockImplementation(() => {});
    vi.mocked(invoke).mockRejectedValue(new Error("no backend"));
    renderTab();
    await waitFor(() => expect(log).toHaveBeenCalled());
    expect(screen.getByText(works)).toBeInTheDocument();
    log.mockRestore();
  });
});
