import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { act, fireEvent, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { invoke } from "@tauri-apps/api/core";
import { ImportDialog } from "../ImportDialog";

const preview = { format: "muttonTextJson", comboCount: 5, groupCount: 1 };
const file = new File(['{"combos":[]}'], "combos.json", { type: "application/json" });

/** Answers each backend command with the given function. */
function mockBackend(commands: Record<string, () => unknown>) {
  vi.mocked(invoke).mockImplementation(async (command) => commands[command]());
}

function renderDialog() {
  const onImportComplete = vi.fn();
  const onClose = vi.fn();
  const dialog = (isOpen: boolean) => (
    <ImportDialog isOpen={isOpen} onClose={onClose} onImportComplete={onImportComplete} />
  );
  const { rerender } = render(dialog(true));
  const chooseFile = () =>
    userEvent.upload(document.querySelector<HTMLInputElement>('input[type="file"]')!, file);
  const setOpen = (isOpen: boolean) => rerender(dialog(isOpen));
  return { chooseFile, onImportComplete, onClose, setOpen };
}

describe("ImportDialog", () => {
  beforeEach(() => {
    vi.mocked(invoke).mockReset();
  });
  afterEach(() => vi.restoreAllMocks());

  it("shows the message of a backend error", async () => {
    mockBackend({
      preview_import: () => {
        throw { code: "IMPORT_ERROR", message: "Unrecognized import format" };
      },
    });
    const { chooseFile } = renderDialog();

    await chooseFile();

    expect(await screen.findByText("Unrecognized import format")).toBeInTheDocument();
  });

  it("reads the same file again when it is chosen a second time", async () => {
    let fixed = false;
    mockBackend({
      preview_import: () => {
        if (!fixed) throw { code: "IMPORT_ERROR", message: "Invalid JSON" };
        return preview;
      },
    });
    const { chooseFile } = renderDialog();
    await chooseFile();
    await screen.findByText("Invalid JSON");

    fixed = true;
    await chooseFile();

    expect(await screen.findByText("Conflict Resolution")).toBeInTheDocument();
    expect(screen.queryByText("Invalid JSON")).not.toBeInTheDocument();
  });

  it("sends the conflict option and shows the counts and reasons from the backend", async () => {
    mockBackend({
      preview_import: () => preview,
      import_combos: () => ({
        importedCount: 3,
        skippedCount: 2,
        errors: ["Combo 'x': Keyword must be at least 2 characters, got 1"],
      }),
    });
    const { chooseFile, onImportComplete } = renderDialog();
    await chooseFile();

    await userEvent.selectOptions(
      await screen.findByRole("combobox", { name: "Conflict Resolution" }),
      "overwrite",
    );
    await userEvent.click(screen.getByRole("button", { name: "Import" }));

    expect(await screen.findByText("Import Complete")).toBeInTheDocument();
    expect(invoke).toHaveBeenCalledWith("import_combos", {
      content: '{"combos":[]}',
      format: "muttonTextJson",
      conflictResolution: "overwrite",
    });
    expect(screen.getByText("Imported").previousSibling).toHaveTextContent("3");
    expect(screen.getByText("Skipped").previousSibling).toHaveTextContent("2");
    expect(screen.getByText("Errors").previousSibling).toHaveTextContent("1");
    expect(screen.getByText(/Combo 'x'/)).toBeInTheDocument();
    expect(onImportComplete).toHaveBeenCalledTimes(1);
  });

  it("shows why an import failed and does not report completion", async () => {
    mockBackend({
      preview_import: () => preview,
      import_combos: () => {
        throw { code: "STORAGE_ERROR", message: "Storage error: disk full" };
      },
    });
    const { chooseFile, onImportComplete } = renderDialog();
    await chooseFile();

    await userEvent.click(await screen.findByRole("button", { name: "Import" }));

    expect(await screen.findByText("Storage error: disk full")).toBeInTheDocument();
    expect(onImportComplete).not.toHaveBeenCalled();
  });

  it("cannot be closed while it imports", async () => {
    let finish = (_result: unknown) => {};
    mockBackend({
      preview_import: () => preview,
      import_combos: () => new Promise((resolve) => (finish = resolve)),
    });
    const { chooseFile, onClose } = renderDialog();
    await chooseFile();
    await userEvent.click(await screen.findByRole("button", { name: "Import" }));

    // Whoever closed it would never learn what has been imported.
    await userEvent.keyboard("{Escape}");
    await userEvent.click(screen.getByRole("button", { name: "Close" }));
    expect(screen.getByRole("button", { name: "Cancel" })).toBeDisabled();
    expect(onClose).not.toHaveBeenCalled();

    await act(async () => finish({ importedCount: 1, skippedCount: 0, errors: [] }));
    expect(screen.getByText("Import Complete")).toBeInTheDocument();
    await userEvent.keyboard("{Escape}");
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("does not show a file that was read after it was closed", async () => {
    let finish = (_preview: unknown) => {};
    mockBackend({ preview_import: () => new Promise((resolve) => (finish = resolve)) });
    const { chooseFile, onClose, setOpen } = renderDialog();
    await chooseFile();
    await vi.waitFor(() => expect(invoke).toHaveBeenCalled());

    await userEvent.click(screen.getByRole("button", { name: "Cancel" }));
    expect(onClose).toHaveBeenCalledTimes(1);
    setOpen(false);
    await act(async () => finish(preview));
    setOpen(true);
    expect(screen.getByRole("button", { name: "Choose File" })).toBeInTheDocument();
    expect(screen.queryByText("combos.json")).not.toBeInTheDocument();
  });

  it("says so if a dropped file cannot be read", async () => {
    renderDialog();
    vi.spyOn(FileReader.prototype, "readAsText").mockImplementation(function (this: FileReader) {
      this.onerror?.(new ProgressEvent("error") as ProgressEvent<FileReader>);
    });
    fireEvent.drop(screen.getByText(/Drag and drop/), { dataTransfer: { files: [file] } });
    expect(await screen.findByRole("alert")).toHaveTextContent("combos.json could not be read");
  });
});
