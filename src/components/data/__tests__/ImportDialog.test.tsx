import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, screen } from "@testing-library/react";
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
  const { container } = render(
    <ImportDialog isOpen onClose={vi.fn()} onImportComplete={onImportComplete} />,
  );
  const chooseFile = () =>
    userEvent.upload(container.querySelector<HTMLInputElement>('input[type="file"]')!, file);
  return { chooseFile, onImportComplete };
}

describe("ImportDialog", () => {
  beforeEach(() => {
    vi.mocked(invoke).mockReset();
  });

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

    await userEvent.selectOptions(await screen.findByRole("combobox"), "overwrite");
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
});
