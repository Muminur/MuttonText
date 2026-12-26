import React, { useState, useEffect, useCallback } from "react";
import { PlusIcon, RotateCcwIcon, TrashIcon } from "lucide-react";
import type { BackupInfo, RestoreResult } from "@/lib/types";
import { listBackups, createBackup, restoreBackup, deleteBackup } from "@/lib/tauri";
import { getErrorMessage } from "@/lib/errors";
import { ConfirmDialog } from "../common/ConfirmDialog";
import { Modal } from "../common/Modal";

interface BackupManagerProps {
  isOpen: boolean;
  onClose: () => void;
  /** Called after a restore has replaced the combos, groups and preferences. */
  onRestored: () => void;
}

function formatDate(iso: string): string {
  try {
    return new Date(iso).toLocaleString();
  } catch {
    return iso;
  }
}

function formatSize(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

function describeRestore({ comboCount, groupCount, preferencesRestored }: RestoreResult): string {
  const combos = comboCount === 1 ? "1 combo" : `${comboCount} combos`;
  const groups = groupCount === 1 ? "1 group" : `${groupCount} groups`;
  return preferencesRestored
    ? `Restored ${combos} in ${groups} and your preferences.`
    : `Restored ${combos} in ${groups}. Your current preferences were kept.`;
}

export const BackupManager: React.FC<BackupManagerProps> = ({ isOpen, onClose, onRestored }) => {
  const [backups, setBackups] = useState<BackupInfo[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState("");
  const [restored, setRestored] = useState<RestoreResult | null>(null);
  const [confirmAction, setConfirmAction] = useState<{
    type: "restore" | "delete";
    id: string;
  } | null>(null);

  const loadBackups = useCallback(async () => {
    setLoading(true);
    setError("");
    try {
      const list = await listBackups();
      setBackups(list);
    } catch (err) {
      setError(getErrorMessage(err));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    if (isOpen) {
      setRestored(null);
      loadBackups();
    }
  }, [isOpen, loadBackups]);

  const handleCreate = useCallback(async () => {
    setError("");
    setRestored(null);
    try {
      await createBackup();
      await loadBackups();
    } catch (err) {
      setError(getErrorMessage(err));
    }
  }, [loadBackups]);

  const handleRestore = useCallback(
    async (id: string) => {
      setError("");
      setRestored(null);
      try {
        setRestored(await restoreBackup(id));
        onRestored();
        // The list now includes the backup made of the replaced data
        await loadBackups();
      } catch (err) {
        setError(getErrorMessage(err));
      }
    },
    [loadBackups, onRestored],
  );

  const handleDelete = useCallback(
    async (id: string) => {
      setError("");
      setRestored(null);
      try {
        await deleteBackup(id);
        await loadBackups();
      } catch (err) {
        setError(getErrorMessage(err));
      }
    },
    [loadBackups],
  );

  const isRestore = confirmAction?.type === "restore";

  return (
    <Modal
      open={isOpen}
      onClose={onClose}
      title="Backup Manager"
      description="Create, restore and delete backups of your combos"
      className="h-[480px] w-[520px]"
    >
      {/* Toolbar */}
      <div className="flex items-center gap-3 border-b dark:border-gray-700 px-6 py-2">
        <button
          onClick={handleCreate}
          className="flex items-center gap-1.5 whitespace-nowrap rounded bg-blue-600 px-3 py-1.5 text-sm text-white hover:bg-blue-700"
        >
          <PlusIcon size={14} />
          Create Backup
        </button>
        <p className="text-xs text-gray-500 dark:text-gray-400">
          The oldest backups are removed beyond the limit in Preferences, Data.
        </p>
      </div>

      {/* Body */}
      <div className="flex-1 overflow-y-auto p-4">
        {loading && (
          <p className="text-center text-sm text-gray-500 dark:text-gray-400">Loading backups...</p>
        )}

        {!loading && backups.length === 0 && (
          <p className="text-center text-sm text-gray-500 dark:text-gray-400">No backups found.</p>
        )}

        {!loading && backups.length > 0 && (
          <div className="space-y-2">
            {backups.map((backup) => (
              <div
                key={backup.id}
                data-testid="backup-row"
                className="flex items-center justify-between rounded border dark:border-gray-700 p-3"
              >
                <div className="min-w-0 flex-1">
                  <p className="text-sm font-medium text-gray-900 dark:text-gray-100">
                    {formatDate(backup.timestamp)}
                  </p>
                  <p className="text-xs text-gray-500 dark:text-gray-400">
                    {backup.valid ? `${backup.comboCount} combos` : "Unreadable file"} &middot;{" "}
                    {formatSize(backup.sizeBytes)}
                  </p>
                </div>
                <div className="flex gap-1">
                  {backup.valid && (
                    <button
                      onClick={() => setConfirmAction({ type: "restore", id: backup.id })}
                      className="rounded p-1.5 text-gray-400 hover:bg-blue-50 dark:hover:bg-blue-900/30 hover:text-blue-600 dark:hover:text-blue-400"
                      title="Restore"
                      aria-label={`Restore the backup of ${formatDate(backup.timestamp)}`}
                    >
                      <RotateCcwIcon size={14} />
                    </button>
                  )}
                  <button
                    onClick={() => setConfirmAction({ type: "delete", id: backup.id })}
                    className="rounded p-1.5 text-gray-400 hover:bg-red-50 dark:hover:bg-red-900/30 hover:text-red-600 dark:hover:text-red-400"
                    title="Delete"
                    aria-label={`Delete the backup of ${formatDate(backup.timestamp)}`}
                  >
                    <TrashIcon size={14} />
                  </button>
                </div>
              </div>
            ))}
          </div>
        )}

        {restored && (
          <div
            role="status"
            className="mt-3 rounded border border-green-200 dark:border-green-800 bg-green-50 dark:bg-green-900/20 p-2 text-xs text-green-700 dark:text-green-400"
          >
            <p>{describeRestore(restored)}</p>
            {restored.warnings.map((warning) => (
              <p key={warning} className="text-yellow-700 dark:text-yellow-400">
                {warning}
              </p>
            ))}
          </div>
        )}

        {error && (
          <div
            role="alert"
            className="mt-3 rounded border border-red-200 dark:border-red-800 bg-red-50 dark:bg-red-900/30 p-2"
          >
            <p className="break-words text-xs text-red-700 dark:text-red-400">{error}</p>
          </div>
        )}
      </div>

      <ConfirmDialog
        open={confirmAction !== null}
        title={isRestore ? "Restore Backup" : "Delete Backup"}
        description={
          isRestore
            ? "Restore this backup? Current data will be replaced; it is backed up first."
            : "Delete this backup? This cannot be undone."
        }
        confirmLabel={isRestore ? "Restore" : "Delete"}
        onConfirm={() => {
          if (!confirmAction) return;
          const handle = isRestore ? handleRestore : handleDelete;
          handle(confirmAction.id);
        }}
        onClose={() => setConfirmAction(null)}
      />

      {/* Footer */}
      <div className="flex justify-end border-t dark:border-gray-700 px-6 py-3">
        <button
          onClick={onClose}
          className="rounded border border-gray-300 dark:border-gray-600 px-4 py-1.5 text-sm text-gray-600 dark:text-gray-300 hover:bg-gray-50 dark:hover:bg-gray-700"
        >
          Close
        </button>
      </div>
    </Modal>
  );
};
