import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { getVersion } from "@tauri-apps/api/app";
import { MenuBar } from "../MenuBar";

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
});
