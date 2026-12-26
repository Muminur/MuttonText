import { describe, it, expect, vi, beforeEach } from "vitest";
import { act, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { getVersion } from "@tauri-apps/api/app";
import { MenuBar } from "../MenuBar";
import { useComboStore } from "../../../stores/comboStore";

const close = vi.fn();
vi.mock("@tauri-apps/api/window", () => ({ getCurrentWindow: () => ({ close }) }));

vi.mock("@tauri-apps/api/app", () => ({
  getVersion: vi.fn(),
}));

async function openAboutDialog() {
  const user = userEvent.setup();
  render(<MenuBar />);
  await user.click(screen.getByTestId("help-menu-trigger"));
  await user.click(await screen.findByRole("menuitem", { name: "About" }));
}

describe("MenuBar About dialog", () => {
  beforeEach(() => {
    vi.mocked(getVersion).mockReset();
  });

  it("shows the app version reported by Tauri", async () => {
    vi.mocked(getVersion).mockResolvedValue("9.8.7");

    await openAboutDialog();

    expect(await screen.findByText("Version: 9.8.7")).toBeInTheDocument();
  });

  it("shows 'unknown' when the version cannot be read outside Tauri", async () => {
    vi.mocked(getVersion).mockRejectedValue(new TypeError("__TAURI_INTERNALS__ is undefined"));

    await openAboutDialog();

    expect(await screen.findByText("Version: unknown")).toBeInTheDocument();
  });

  it("is closed with Escape and gives the focus back to the menu", async () => {
    vi.mocked(getVersion).mockResolvedValue("9.8.7");
    await openAboutDialog();
    const dialog = await screen.findByRole("dialog", { name: "MuttonText" });
    await waitFor(() => expect(dialog).toContainElement(document.activeElement as HTMLElement));

    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(dialog).not.toBeInTheDocument());
    await waitFor(() => expect(screen.getByRole("button", { name: "Help" })).toHaveFocus());
  });
});

describe("MenuBar", () => {
  beforeEach(() => {
    vi.mocked(getVersion).mockResolvedValue("1.0.0");
    close.mockReset();
    useComboStore.setState({ actionError: null });
  });

  it("has no menu whose items do nothing", async () => {
    await act(async () => void render(<MenuBar />));
    expect(screen.getAllByRole("button").map((button) => button.textContent)).toEqual([
      "File",
      "Combos",
      "Groups",
      "Help",
    ]);
  });

  it("closes the window with Exit and says why that failed", async () => {
    const exit = async () => {
      await userEvent.click(screen.getByRole("button", { name: "File" }));
      await userEvent.click(await screen.findByRole("menuitem", { name: "Exit" }));
    };
    render(<MenuBar />);
    close.mockResolvedValue(undefined);
    await exit();
    expect(close).toHaveBeenCalledTimes(1);
    expect(useComboStore.getState().actionError).toBeNull();

    close.mockRejectedValue("window.close not allowed");
    await exit();
    await waitFor(() =>
      expect(useComboStore.getState().actionError).toBe("window.close not allowed"),
    );
  });
});
