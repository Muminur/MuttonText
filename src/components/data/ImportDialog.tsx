import React, { useState, useCallback, useRef } from "react";
import { UploadIcon, FileIcon, AlertCircleIcon, CheckCircleIcon } from "lucide-react";
import type { ImportPreview, ImportResult, ConflictResolution } from "@/lib/types";
import { previewImport, importCombos } from "@/lib/tauri";
import { getErrorMessage } from "@/lib/errors";
import { Modal } from "../common/Modal";

interface ImportDialogProps {
  isOpen: boolean;
  onClose: () => void;
  onImportComplete: () => void;
}

type Stage = "select" | "preview" | "importing" | "results";

const FORMAT_LABELS: Record<string, string> = {
  beeftextJson: "Beeftext JSON",
  beeftextCsv: "Beeftext CSV",
  textExpanderCsv: "TextExpander CSV",
  muttonTextJson: "MuttonText JSON",
};

const MAX_FILE_SIZE = 10 * 1024 * 1024; // 10 MB

export const ImportDialog: React.FC<ImportDialogProps> = ({
  isOpen,
  onClose,
  onImportComplete,
}) => {
  const [stage, setStage] = useState<Stage>("select");
  const [fileContent, setFileContent] = useState<string>("");
  const [fileName, setFileName] = useState<string>("");
  const [preview, setPreview] = useState<ImportPreview | null>(null);
  const [conflict, setConflict] = useState<ConflictResolution>("skip");
  const [result, setResult] = useState<ImportResult | null>(null);
  const [error, setError] = useState<string>("");
  const [isDragging, setIsDragging] = useState(false);
  const fileInputRef = useRef<HTMLInputElement>(null);
  /** Counts the files, so that an answer about an earlier one can be ignored */
  const currentFile = useRef(0);

  const reset = useCallback(() => {
    currentFile.current++;
    setStage("select");
    setFileContent("");
    setFileName("");
    setPreview(null);
    setConflict("skip");
    setResult(null);
    setError("");
    setIsDragging(false);
  }, []);

  const handleClose = useCallback(() => {
    // The import cannot be stopped, and its result has to be seen.
    if (stage === "importing") return;
    reset();
    onClose();
  }, [stage, reset, onClose]);

  const readFile = useCallback((file: File) => {
    const id = ++currentFile.current;
    setError("");
    if (file.size > MAX_FILE_SIZE) {
      setError("File exceeds 10 MB size limit");
      return;
    }
    const reader = new FileReader();
    reader.onerror = () => {
      if (id === currentFile.current) setError(`${file.name} could not be read`);
    };
    reader.onload = async () => {
      const content = reader.result as string;
      try {
        const filePreview = await previewImport(content);
        if (id !== currentFile.current) return;
        setFileContent(content);
        setFileName(file.name);
        setPreview(filePreview);
        setStage("preview");
      } catch (err) {
        if (id === currentFile.current) setError(getErrorMessage(err));
      }
    };
    reader.readAsText(file);
  }, []);

  const handleFileSelect = (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    // Otherwise choosing the same file again would not trigger a change event
    e.target.value = "";
    if (file) readFile(file);
  };

  const handleDrop = (e: React.DragEvent) => {
    e.preventDefault();
    setIsDragging(false);
    const file = e.dataTransfer.files[0];
    if (file) readFile(file);
  };

  const handleImport = useCallback(async () => {
    if (!preview || !fileContent) return;
    setStage("importing");
    setError("");
    try {
      const r = await importCombos(fileContent, preview.format, conflict);
      setResult(r);
      setStage("results");
      onImportComplete();
    } catch (err) {
      setError(getErrorMessage(err));
      setStage("preview");
    }
  }, [preview, fileContent, conflict, onImportComplete]);

  return (
    <Modal
      open={isOpen}
      onClose={handleClose}
      title="Import Combos"
      description="Adds the combos of a file to your own"
      className="w-[480px]"
    >
      {/* Body */}
      <div className="min-h-0 overflow-y-auto p-6">
        {stage === "select" && (
          <div className="space-y-4">
            <div
              className={`flex flex-col items-center justify-center rounded-lg border-2 border-dashed p-8 transition-colors ${
                isDragging
                  ? "border-blue-500 bg-blue-50 dark:bg-blue-900/20"
                  : "border-gray-300 dark:border-gray-600 hover:border-gray-400 dark:hover:border-gray-500"
              }`}
              onDragOver={(e) => {
                e.preventDefault();
                setIsDragging(true);
              }}
              onDragLeave={() => setIsDragging(false)}
              onDrop={handleDrop}
            >
              <UploadIcon size={32} className="mb-2 text-gray-400" />
              <p className="text-sm text-gray-600 dark:text-gray-400">
                Drag and drop a file here, or
              </p>
              <button
                onClick={() => fileInputRef.current?.click()}
                className="mt-2 rounded bg-blue-600 px-4 py-1.5 text-sm text-white hover:bg-blue-700"
              >
                Choose File
              </button>
              <input
                ref={fileInputRef}
                type="file"
                accept=".json,.csv,.txt"
                onChange={handleFileSelect}
                className="hidden"
              />
            </div>
            <p className="text-xs text-gray-500 dark:text-gray-400">
              Supported formats: MuttonText JSON, Beeftext JSON/CSV, TextExpander CSV
            </p>
          </div>
        )}

        {stage === "preview" && preview && (
          <div className="space-y-4">
            <div className="flex items-center gap-2 rounded border dark:border-gray-600 bg-gray-50 dark:bg-gray-700 p-3">
              <FileIcon size={16} className="shrink-0 text-gray-500 dark:text-gray-400" />
              <span className="min-w-0 break-words text-sm text-gray-700 dark:text-gray-300">
                {fileName}
              </span>
            </div>
            <div className="grid grid-cols-3 gap-3 text-center">
              <div className="rounded border dark:border-gray-600 p-2">
                <div className="text-lg font-semibold text-gray-900 dark:text-gray-100">
                  {preview.comboCount}
                </div>
                <div className="text-xs text-gray-500 dark:text-gray-400">Combos</div>
              </div>
              <div className="rounded border dark:border-gray-600 p-2">
                <div className="text-lg font-semibold text-gray-900 dark:text-gray-100">
                  {preview.groupCount}
                </div>
                <div className="text-xs text-gray-500 dark:text-gray-400">Groups</div>
              </div>
              <div className="rounded border dark:border-gray-600 p-2">
                <div className="text-sm font-medium text-gray-900 dark:text-gray-100">
                  {FORMAT_LABELS[preview.format] ?? preview.format}
                </div>
                <div className="text-xs text-gray-500 dark:text-gray-400">Format</div>
              </div>
            </div>

            <div className="space-y-2">
              <label
                htmlFor="conflict-resolution"
                className="block text-sm font-medium text-gray-700 dark:text-gray-300"
              >
                Conflict Resolution
              </label>
              <select
                id="conflict-resolution"
                value={conflict}
                onChange={(e) => setConflict(e.target.value as ConflictResolution)}
                className="block w-full rounded border border-gray-300 dark:border-gray-600 px-3 py-2 text-sm focus:border-blue-500 focus:outline-none dark:bg-gray-700 dark:text-gray-100"
              >
                <option value="skip">Skip duplicates</option>
                <option value="overwrite">Overwrite existing</option>
                <option value="rename">Rename imported</option>
              </select>
            </div>
          </div>
        )}

        {stage === "importing" && (
          <div className="flex flex-col items-center py-8">
            <div className="h-8 w-8 animate-spin rounded-full border-4 border-blue-600 border-t-transparent" />
            <p className="mt-3 text-sm text-gray-600 dark:text-gray-400">Importing combos...</p>
          </div>
        )}

        {stage === "results" && result && (
          <div className="space-y-3">
            <div className="flex items-center gap-2">
              <CheckCircleIcon size={20} className="text-green-600" />
              <span className="font-medium text-gray-900 dark:text-gray-100">Import Complete</span>
            </div>
            <div className="grid grid-cols-3 gap-3 text-center">
              <div className="rounded border border-green-200 dark:border-green-800 bg-green-50 dark:bg-green-900/20 p-2">
                <div className="text-lg font-semibold text-green-700 dark:text-green-400">
                  {result.importedCount}
                </div>
                <div className="text-xs text-green-600 dark:text-green-500">Imported</div>
              </div>
              <div className="rounded border border-yellow-200 dark:border-yellow-800 bg-yellow-50 dark:bg-yellow-900/20 p-2">
                <div className="text-lg font-semibold text-yellow-700 dark:text-yellow-400">
                  {result.skippedCount}
                </div>
                <div className="text-xs text-yellow-600 dark:text-yellow-500">Skipped</div>
              </div>
              <div className="rounded border border-red-200 dark:border-red-800 bg-red-50 dark:bg-red-900/20 p-2">
                <div className="text-lg font-semibold text-red-700 dark:text-red-400">
                  {result.errors.length}
                </div>
                <div className="text-xs text-red-600 dark:text-red-500">Errors</div>
              </div>
            </div>
            {result.errors.length > 0 && (
              <div className="max-h-32 overflow-y-auto rounded border border-red-200 dark:border-red-800 bg-red-50 dark:bg-red-900/30 p-2">
                {result.errors.map((err, i) => (
                  <p key={i} className="break-words text-xs text-red-700 dark:text-red-400">
                    {err}
                  </p>
                ))}
              </div>
            )}
          </div>
        )}

        {error && (
          <div
            role="alert"
            className="mt-3 flex items-center gap-2 rounded border border-red-200 dark:border-red-800 bg-red-50 dark:bg-red-900/30 p-2"
          >
            <AlertCircleIcon size={16} className="shrink-0 text-red-600 dark:text-red-400" />
            <p className="min-w-0 break-words text-xs text-red-700 dark:text-red-400">{error}</p>
          </div>
        )}
      </div>

      {/* Footer */}
      <div className="flex justify-end gap-2 border-t dark:border-gray-700 px-6 py-3">
        {stage === "results" ? (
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
              disabled={stage === "importing"}
              className="rounded border border-gray-300 dark:border-gray-600 px-4 py-1.5 text-sm text-gray-600 dark:text-gray-300 hover:bg-gray-50 dark:hover:bg-gray-700 disabled:opacity-50"
            >
              Cancel
            </button>
            {stage === "preview" && (
              <button
                onClick={handleImport}
                className="rounded bg-blue-600 px-4 py-1.5 text-sm text-white hover:bg-blue-700"
              >
                Import
              </button>
            )}
          </>
        )}
      </div>
    </Modal>
  );
};
