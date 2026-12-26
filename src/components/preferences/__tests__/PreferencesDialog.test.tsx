import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { invoke } from "@tauri-apps/api/core";
import { createDefaultPreferences } from "../../../lib/utils";
import { usePreferencesStore } from "../../../stores/preferencesStore";
import { PreferencesDialog } from "../PreferencesDialog";
import type { Preferences } from "../../../lib/types";

const failure = { code: "STORAGE_ERROR", message: "disk full" };
const saved: Preferences = { ...createDefaultPreferences(), excludedApps: ["keepassxc"] };

let commands: Record<string, () => unknown>;
const button = (name: string) => screen.getByRole("button", { name });
const calls = (command: string) =>
  vi.mocked(invoke).mock.calls.filter(([name]) => name === command).length;

async function openDialog() {
  const onClose = vi.fn();
  render(<PreferencesDialog isOpen onClose={onClose} />);
  await waitFor(() => expect(usePreferencesStore.getState().loading).toBe(false));
  return onClose;
}

describe("PreferencesDialog", () => {
  beforeEach(() => {
    vi.stubGlobal("matchMedia", () => ({ matches: false }));
    document.documentElement.classList.remove("dark");
    commands = {
      get_preferences: () => saved,
      update_preferences: () => undefined,
      get_engine_status: () => ({ exclusionsSupported: true }),
    };
    vi.mocked(invoke).mockReset();
    vi.mocked(invoke).mockImplementation(async (command) => commands[command]());
    usePreferencesStore.setState(usePreferencesStore.getInitialState(), true);
  });

  it("cannot save over the stored preferences when they failed to load", async () => {
    for (const known of [null, saved]) {
      commands.get_preferences = () => Promise.reject(failure);
      usePreferencesStore.setState({ preferences: known });
      const { unmount } = render(<PreferencesDialog isOpen onClose={vi.fn()} />);

      expect(await screen.findByRole("alert")).toHaveTextContent("disk full");
      expect(button("Save")).toBeDisabled();
      expect(button("Reset to Defaults")).toBeDisabled();
      await userEvent.click(button("Save"));
      expect(calls("update_preferences")).toBe(0);
      unmount();
    }
  });

  it("can try again after loading failed", async () => {
    commands.get_preferences = () => Promise.reject(failure);
    const onClose = await openDialog();
    commands.get_preferences = () => saved;
    await userEvent.click(button("Try again"));
    await waitFor(() => expect(button("Save")).toBeEnabled());
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();

    await userEvent.click(button("Save"));
    expect(invoke).toHaveBeenCalledWith("update_preferences", { preferences: saved });
    await waitFor(() => expect(onClose).toHaveBeenCalled());
  });

  it("stays open and says why saving failed", async () => {
    commands.update_preferences = () => Promise.reject(failure);
    const onClose = await openDialog();
    await userEvent.click(button("Save"));
    expect(await screen.findByRole("alert")).toHaveTextContent("disk full");
    expect(onClose).not.toHaveBeenCalled();
    // Another attempt is possible.
    expect(button("Save")).toBeEnabled();
  });

  it("says why resetting failed", async () => {
    commands.reset_preferences = () => Promise.reject(failure);
    await openDialog();
    await userEvent.click(button("Reset to Defaults"));
    expect(await screen.findByRole("alert")).toHaveTextContent("disk full");
  });

  it("shows the defaults after a reset, and keeps them when cancelled", async () => {
    commands.get_preferences = () => ({ ...saved, theme: "dark" });
    commands.reset_preferences = () => ({ ...createDefaultPreferences(), theme: "light" });
    document.documentElement.classList.add("dark");
    usePreferencesStore.setState({ preferences: { ...saved, theme: "dark" } });
    await openDialog();
    await userEvent.click(screen.getByRole("tab", { name: "Advanced" }));
    expect(screen.getByText("keepassxc")).toBeInTheDocument();

    await userEvent.click(button("Reset to Defaults"));
    expect(await screen.findByText("No excluded applications")).toBeInTheDocument();

    // The reset has been saved already, so there is no old theme to go back to.
    await userEvent.click(button("Cancel"));
    expect(document.documentElement).not.toHaveClass("dark");
  });

  it("does not show an old error when it is opened again", async () => {
    usePreferencesStore.setState({ error: "old problem" });
    await openDialog();
    expect(screen.queryByText("old problem")).not.toBeInTheDocument();
  });
});
