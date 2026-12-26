import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { act, render, screen, waitFor, within } from "@testing-library/react";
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

/** Resetting has to be confirmed. */
async function reset() {
  await userEvent.click(button("Reset to Defaults"));
  await userEvent.click(await screen.findByRole("button", { name: "Reset" }));
}

async function openDialog() {
  const onClose = vi.fn();
  render(<PreferencesDialog isOpen onClose={onClose} />);
  await waitFor(() => expect(usePreferencesStore.getState().loading).toBe(false));
  return onClose;
}

describe("PreferencesDialog", () => {
  beforeEach(() => {
    vi.stubGlobal("matchMedia", () => ({
      matches: false,
      addEventListener: vi.fn(),
      removeEventListener: vi.fn(),
    }));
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

  afterEach(() => vi.unstubAllGlobals());

  // The end of saving would close the dialog that has been opened in the meantime.
  it("stays open until saving has ended", async () => {
    let finish: (value?: unknown) => void;
    commands.update_preferences = () => new Promise((resolve) => (finish = resolve));
    const onClose = await openDialog();
    await userEvent.click(button("Save"));

    expect(button("Cancel")).toBeDisabled();
    await userEvent.click(button("Close"));
    await userEvent.keyboard("{Escape}");
    expect(onClose).not.toHaveBeenCalled();
    await act(async () => finish());
    expect(onClose).toHaveBeenCalledTimes(1);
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
    await reset();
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

    await reset();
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

  it("asks before it resets, and saving afterwards does not undo that", async () => {
    const defaults = { ...createDefaultPreferences(), playSound: true };
    commands.reset_preferences = () => defaults;
    await openDialog();
    // A change that has not been saved is discarded as well.
    await userEvent.click(screen.getByRole("checkbox", { name: /Enable snippet expansion/ }));
    await userEvent.click(button("Reset to Defaults"));
    const question = await screen.findByRole("alertdialog", { name: "Reset Preferences" });
    expect(question).toHaveAccessibleDescription(/excluded applications/);
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(button("Reset to Defaults")).toHaveFocus());
    expect(calls("reset_preferences")).toBe(0);

    await reset();
    const playSound = screen.getByRole("checkbox", { name: /Play sound/ });
    await waitFor(() => expect(playSound).toBeChecked());
    expect(screen.getByRole("checkbox", { name: /Enable snippet expansion/ })).toBeChecked();
    await userEvent.click(button("Save"));
    expect(invoke).toHaveBeenCalledWith("update_preferences", { preferences: defaults });
  });

  it("closes with Escape and goes back to the saved theme", async () => {
    usePreferencesStore.setState({ preferences: { ...saved, theme: "light" } });
    commands.get_preferences = () => ({ ...saved, theme: "light" });
    const onClose = await openDialog();
    await userEvent.click(screen.getByRole("tab", { name: "Appearance" }));
    const theme = screen.getByRole("group", { name: "Theme" });
    const dark = within(theme).getByRole("button", { name: "dark" });
    await userEvent.click(dark);
    expect(dark).toHaveAttribute("aria-pressed", "true");
    expect(document.documentElement).toHaveClass("dark");

    await userEvent.keyboard("{Escape}");
    expect(onClose).toHaveBeenCalledTimes(1);
    expect(document.documentElement).not.toHaveClass("dark");
  });

  it("has tabs that the arrow keys change", async () => {
    await openDialog();
    await userEvent.click(screen.getByRole("tab", { name: "Behavior" }));
    await userEvent.keyboard("{ArrowDown}{ArrowDown}");
    expect(screen.getByRole("tab", { name: "Shortcuts" })).toHaveFocus();
    expect(screen.getByRole("tabpanel", { name: "Shortcuts" })).toBeInTheDocument();
  });

  it("does not offer what does not work yet", async () => {
    await openDialog();
    const note = /not available yet/i;
    const controls: [string, string, RegExp[]][] = [
      ["Appearance", "checkbox", [/Show in system tray/, /Start minimized/]],
      ["Shortcuts", "textbox", [/Picker shortcut/, /Combo trigger shortcut/]],
      ["Updates", "checkbox", [/Automatically check for updates/]],
    ];
    for (const [tab, role, names] of controls) {
      await userEvent.click(screen.getByRole("tab", { name: tab }));
      for (const name of names) {
        const control = await screen.findByRole(role, { name });
        expect(control).toBeDisabled();
        expect(control).toHaveAccessibleDescription(note);
      }
    }
    await userEvent.click(screen.getByRole("tab", { name: "Appearance" }));
    expect(screen.getByRole("checkbox", { name: /Start at login/ })).toBeEnabled();
    await userEvent.click(screen.getByRole("tab", { name: "Behavior" }));
    expect(screen.getByRole("checkbox", { name: /Play sound/ })).toBeEnabled();
    expect(screen.getByRole("combobox", { name: "Default matching mode" })).toBeEnabled();
  });
});
