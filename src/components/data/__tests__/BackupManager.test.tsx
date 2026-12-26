import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { invoke } from "@tauri-apps/api/core";
import { BackupManager } from "../BackupManager";

const backup = {
  id: "20260101_120000_000",
  timestamp: "2026-01-01T12:00:00Z",
  sizeBytes: 2048,
  comboCount: 12,
  valid: true,
};
const unreadable = { ...backup, id: "cut", sizeBytes: 5, comboCount: 0, valid: false };

/** Answers each backend command with the given function. */
function mockBackend(commands: Record<string, () => unknown>) {
  vi.mocked(invoke).mockImplementation(async (command) => commands[command]());
}

async function restoreFirstBackup() {
  await userEvent.click(await screen.findByTitle("Restore"));
  await userEvent.click(screen.getByText("Restore", { selector: "button" }));
}

describe("BackupManager", () => {
  beforeEach(() => {
    vi.mocked(invoke).mockReset();
  });

  it("restores a backup, reports what was restored and lets the app refresh", async () => {
    const onRestored = vi.fn();
    mockBackend({
      list_backups: () => [backup],
      restore_backup: () => ({
        comboCount: 12,
        groupCount: 3,
        preferencesRestored: true,
        warnings: [],
      }),
    });
    render(<BackupManager isOpen onClose={vi.fn()} onRestored={onRestored} />);

    await restoreFirstBackup();

    const status = await screen.findByRole("status");
    expect(status).toHaveTextContent("Restored 12 combos in 3 groups and your preferences.");
    expect(invoke).toHaveBeenCalledWith("restore_backup", { backupId: backup.id });
    expect(onRestored).toHaveBeenCalledTimes(1);
    // The safety backup made before the restore shows up in the list.
    const lists = vi.mocked(invoke).mock.calls.filter(([command]) => command === "list_backups");
    expect(lists).toHaveLength(2);
  });

  it("tells when preferences were not restored, and shows warnings", async () => {
    mockBackend({
      list_backups: () => [backup],
      restore_backup: () => ({
        comboCount: 1,
        groupCount: 1,
        preferencesRestored: false,
        warnings: ["1 combo(s) were restored switched off"],
      }),
    });
    render(<BackupManager isOpen onClose={vi.fn()} onRestored={vi.fn()} />);

    await restoreFirstBackup();

    const status = await screen.findByRole("status");
    expect(status).toHaveTextContent(
      "Restored 1 combo in 1 group. Your current preferences were kept.",
    );
    expect(status).toHaveTextContent("1 combo(s) were restored switched off");
  });

  it("shows why a restore failed and does not refresh the app", async () => {
    const onRestored = vi.fn();
    mockBackend({
      list_backups: () => [backup],
      restore_backup: () => {
        throw { code: "BACKUP_IO_ERROR", message: "IO error: disk full" };
      },
    });
    render(<BackupManager isOpen onClose={vi.fn()} onRestored={onRestored} />);

    await restoreFirstBackup();

    expect(await screen.findByText("IO error: disk full")).toBeInTheDocument();
    expect(screen.queryByRole("status")).not.toBeInTheDocument();
    expect(onRestored).not.toHaveBeenCalled();
  });

  it("asks before it restores, and names the backup for a screen reader", async () => {
    mockBackend({ list_backups: () => [backup] });
    const onClose = vi.fn();
    render(<BackupManager isOpen onClose={onClose} onRestored={vi.fn()} />);
    const restore = await screen.findByRole("button", { name: /^Restore the backup of .*2026/ });
    expect(screen.getByRole("button", { name: /^Delete the backup of .*2026/ })).toBeVisible();

    await userEvent.click(restore);
    const question = await screen.findByRole("alertdialog", { name: "Restore Backup" });
    expect(question).toHaveAccessibleDescription(/Current data will be replaced/);
    await userEvent.keyboard("{Escape}");
    // Only the question is closed, and the focus is back where it was.
    expect(onClose).not.toHaveBeenCalled();
    await waitFor(() => expect(restore).toHaveFocus());
    expect(invoke).not.toHaveBeenCalledWith("restore_backup", expect.anything());
    await userEvent.keyboard("{Escape}");
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("lists an unreadable backup so that it can be deleted but not restored", async () => {
    mockBackend({ list_backups: () => [backup, unreadable], delete_backup: () => null });
    render(<BackupManager isOpen onClose={vi.fn()} onRestored={vi.fn()} />);

    const row = (await screen.findByText(/Unreadable file/)).closest<HTMLElement>(
      "[data-testid=backup-row]",
    )!;
    expect(within(row).queryByTitle("Restore")).not.toBeInTheDocument();
    expect(screen.getAllByTitle("Restore")).toHaveLength(1);

    await userEvent.click(within(row).getByTitle("Delete"));
    await userEvent.click(screen.getByText("Delete", { selector: "button" }));
    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith("delete_backup", { backupId: unreadable.id }),
    );
  });

  it.each([
    ["list_backups", async () => {}],
    ["create_backup", () => userEvent.click(screen.getByRole("button", { name: "Create Backup" }))],
  ])("shows the message of a backend error from %s", async (failing, act) => {
    mockBackend({
      list_backups: () => [],
      [failing]: () => {
        throw { code: "BACKUP_IO_ERROR", message: "IO error: access denied" };
      },
    });
    render(<BackupManager isOpen onClose={vi.fn()} onRestored={vi.fn()} />);

    await act();

    expect(await screen.findByText("IO error: access denied")).toBeInTheDocument();
  });
});
