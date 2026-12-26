import React, { useState, useCallback } from "react";
import { DownloadIcon, CheckCircleIcon } from "lucide-react";
import type { ExportFormat } from "@/lib/types";
import { exportCombosToFile } from "@/lib/tauri";
import { getErrorMessage } from "@/lib/errors";
import { Modal } from "../common/Modal";

interface ExportDialogProps {
  isOpen: boolean;
  onClose: () => void;
}

const FORMATS: { value: ExportFormat; label: string; extension: string; note: string }[] = [
  {
    value: "muttonTextJson",
    label: "MuttonText JSON",
    extension: ".json",
    note: "Everything, for importing into MuttonText.",
  },
  {
    value: "textExpanderCsv",
    label: "TextExpander CSV",
    extension: ".csv",
    // The backend writes the text unchanged, so "=1+1" would run as a formula.
    note: "For importing into another app. Do not open it in a spreadsheet: text that starts with =, +, - or @ would run as a formula.",
  },
  {
    value: "cheatsheetCsv",
    label: "Cheatsheet CSV",
    extension: ".csv",
    note: "A list of your keywords for a spreadsheet. It has no snippets and cannot be imported again.",
  },
];

export const ExportDialog: React.FC<ExportDialogProps> = ({ isOpen, onClose }) => {
  const [format, setFormat] = useState<ExportFormat>("muttonTextJson");
  const [exporting, setExporting] = useState(false);
  /** Where the file is, once there is one */
  const [savedTo, setSavedTo] = useState<string | null>(null);
  const [error, setError] = useState("");

  const handleClose = useCallback(() => {
    // Where the file is has to be seen, and not when the dialog is opened again.
    if (exporting) return;
    setFormat("muttonTextJson");
    setSavedTo(null);
    setError("");
    onClose();
  }, [exporting, onClose]);

  const handleExport = useCallback(async () => {
    setExporting(true);
    setError("");
    try {
      setSavedTo(await exportCombosToFile(format));
    } catch (err) {
      setError(getErrorMessage(err));
    } finally {
      setExporting(false);
    }
  }, [format]);

  return (
    <Modal
      open={isOpen}
      onClose={handleClose}
      title="Export Combos"
      description="Saves your combos as a file in the downloads folder"
      className="w-[400px]"
    >
      {/* Body */}
      <div className="min-h-0 overflow-y-auto p-6">
        {savedTo !== null ? (
          <div role="status" className="flex flex-col items-center py-4 text-center">
            <CheckCircleIcon size={32} className="text-green-600" />
            <p className="mt-2 font-medium text-gray-900 dark:text-gray-100">Export Successful</p>
            <p className="mt-1 w-full break-words text-sm text-gray-500 dark:text-gray-400">
              Saved to {savedTo}
            </p>
          </div>
        ) : (
          <div className="space-y-4">
            <div className="space-y-2" role="radiogroup" aria-labelledby="export-format-label">
              <p
                id="export-format-label"
                className="text-sm font-medium text-gray-700 dark:text-gray-300"
              >
                Export Format
              </p>
              {FORMATS.map((f) => (
                <label
                  key={f.value}
                  className="flex cursor-pointer items-center gap-3 rounded border dark:border-gray-600 p-3 hover:bg-gray-50 dark:hover:bg-gray-700"
                >
                  <input
                    type="radio"
                    name="export-format"
                    value={f.value}
                    checked={format === f.value}
                    onChange={() => setFormat(f.value)}
                    className="h-4 w-4 text-blue-600"
                  />
                  <div>
                    <span className="text-sm font-medium text-gray-700 dark:text-gray-300">
                      {f.label}
                    </span>
                    <span className="ml-2 text-xs text-gray-400 dark:text-gray-500">
                      {f.extension}
                    </span>
                    <p className="text-xs text-gray-500 dark:text-gray-400">{f.note}</p>
                  </div>
                </label>
              ))}
            </div>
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

      {/* Footer */}
      <div className="flex justify-end gap-2 border-t dark:border-gray-700 px-6 py-3">
        {savedTo !== null ? (
          <button
            onClick={handleClose}
            className="rounded bg-blue-600 px-4 py-1.5 text-sm text-white hover:bg-blue-700"
          >
            Done
          </button>
        ) : (
          <>
            <button
              onClick={handleClose}
              disabled={exporting}
              className="rounded border border-gray-300 dark:border-gray-600 px-4 py-1.5 text-sm text-gray-600 dark:text-gray-300 hover:bg-gray-50 dark:hover:bg-gray-700 disabled:opacity-50"
            >
              Cancel
            </button>
            <button
              onClick={handleExport}
              disabled={exporting}
              className="flex items-center gap-1.5 rounded bg-blue-600 px-4 py-1.5 text-sm text-white hover:bg-blue-700 disabled:opacity-50"
            >
              <DownloadIcon size={14} />
              {exporting ? "Exporting..." : "Export"}
            </button>
          </>
        )}
      </div>
    </Modal>
  );
};
