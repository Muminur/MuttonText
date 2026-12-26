import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { render, screen, waitFor } from "@testing-library/react";
import { invoke } from "@tauri-apps/api/core";
import { createDefaultPreferences } from "@/lib/utils";
import type { EngineStatus, PasteMethod } from "@/lib/types";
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

  // Names are compared with the class of the window, which has no file extension.
  it("gives an example that can match an application", async () => {
    vi.mocked(invoke).mockResolvedValue(status(true));
    renderTab();
    await waitFor(() => expect(invoke).toHaveBeenCalled());
    const example = screen.getByLabelText("Excluded applications").getAttribute("placeholder");
    expect(example).toBe("Application name (e.g. keepassxc)");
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

  // What the options do is in `substitution.rs`.
  describe("paste method", () => {
    const linux = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/605.1.15";
    const mac = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15";
    afterEach(() => vi.restoreAllMocks());

    it.each<[string, PasteMethod, string[]]>([
      [linux, "clipboard", ["Paste from the clipboard (Ctrl+V)", "Type the text (xdotool)"]],
      [mac, "clipboard", ["Paste from the clipboard (Cmd+V)", "Type the text (key presses)"]],
      // The value that is stored has to be shown, even if another one does the same.
      [
        linux,
        "xdotoolType",
        [
          "Paste from the clipboard (Ctrl+V)",
          "Type the text (xdotool)",
          "xdotool (same as typing)",
        ],
      ],
      [
        mac,
        "xdotoolType",
        [
          "Paste from the clipboard (Cmd+V)",
          "Type the text (key presses)",
          "AppleScript (same as the clipboard)",
        ],
      ],
    ])("says what the options do on %s with %s", async (userAgent, pasteMethod, labels) => {
      vi.spyOn(navigator, "userAgent", "get").mockReturnValue(userAgent);
      vi.mocked(invoke).mockResolvedValue(status(true));
      const preferences = { ...createDefaultPreferences(), pasteMethod };
      render(<AdvancedTab preferences={preferences} onChange={vi.fn()} />);
      await waitFor(() => expect(invoke).toHaveBeenCalled());

      const field = screen.getByRole<HTMLSelectElement>("combobox", { name: "Paste method" });
      expect([...field.options].map((option) => option.text)).toEqual(labels);
      expect(field).toHaveValue(pasteMethod);
      expect(field).toHaveAccessibleDescription(/slower.*line break.*Enter/);
    });
  });
});
