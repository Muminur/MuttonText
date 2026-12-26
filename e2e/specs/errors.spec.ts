// Whatever the backend refuses has to be told in words, and must not lose anything.
import {
  chooseFromMenuBar,
  chooseFromRowMenu,
  chooseImportFile,
  comboRow,
  confirm,
  enabledBox,
  groupRow,
} from "../support/app";
import { expect, test } from "../support/test";

const storageError = (reason: string) => ({
  code: "STORAGE_ERROR",
  message: `Storage error: IO error: ${reason}`,
});
const DENIED = storageError("Permission denied (os error 13)");
const DISK_FULL = storageError("No space left on device (os error 28)");

// An error that is put into a text without its message shows up like this.
test.afterEach(({ page }) => expect(page.locator("body")).not.toContainText("[object Object]"));

test.describe("loading", () => {
  test("the combos fail to load, and load again", async ({ page, backend }) => {
    backend.fail("get_all_combos", DENIED);
    await page.goto("/");
    const alert = page.getByRole("alert");
    await expect(alert).toContainText("Error loading combos");
    await expect(alert).toContainText(DENIED.message);
    await expect(groupRow(page, "Work")).toBeVisible();

    await alert.getByRole("button", { name: "Try again" }).click();
    await expect(alert).toContainText(DENIED.message);

    backend.recover("get_all_combos");
    await alert.getByRole("button", { name: "Try again" }).click();
    await expect(comboRow(page, "Email signature")).toBeVisible();
    await expect(alert).toBeHidden();
  });

  test("the groups fail to load, and load again", async ({ page, backend }) => {
    backend.fail("get_all_groups", DENIED);
    await page.goto("/");
    const alert = page.getByRole("alert");
    await expect(alert).toContainText(`The groups could not be loaded: ${DENIED.message}`);
    await expect(comboRow(page, "Email signature")).toBeVisible();

    backend.recover("get_all_groups");
    await alert.getByRole("button", { name: "Try again" }).click();
    await expect(groupRow(page, "Work")).toBeVisible();
    await expect(alert).toBeHidden();
  });

  test("the preferences fail to load, and cannot be overwritten", async ({ page, backend }) => {
    backend.fail("get_preferences", DENIED);
    await page.goto("/");
    await chooseFromMenuBar(page, "File", "Preferences");
    const dialog = page.getByRole("dialog", { name: "Preferences" });
    await expect(dialog.getByRole("alert")).toContainText(
      `The preferences could not be loaded: ${DENIED.message}`,
    );
    await expect(dialog.getByRole("button", { name: "Save" })).toBeDisabled();
    await expect(dialog.getByRole("button", { name: "Reset to Defaults" })).toBeDisabled();

    backend.recover("get_preferences");
    await dialog.getByRole("button", { name: "Try again" }).click();
    await expect(dialog.getByRole("checkbox", { name: "Enable snippet expansion" })).toBeChecked();
    await expect(dialog.getByRole("button", { name: "Save" })).toBeEnabled();
  });
});

test.describe("saving", () => {
  test("a new combo with a keyword that is in use", async ({ page, backend }) => {
    await page.goto("/");
    await page.getByRole("button", { name: "New Combo" }).click();
    const editor = page.getByRole("dialog", { name: "Create Combo" });
    await editor.getByRole("textbox", { name: "Keyword" }).fill("mysig");
    await editor.getByRole("textbox", { name: "Snippet" }).fill("Another signature");
    await editor.getByRole("button", { name: "Save" }).click();

    await expect(editor.getByRole("alert")).toHaveText(
      "Keyword 'mysig' is already used by the combo 'Email signature'",
    );
    await expect(editor.getByRole("textbox", { name: "Snippet" })).toHaveValue("Another signature");
    expect(backend.combos).toHaveLength(11);

    await editor.getByRole("textbox", { name: "Keyword" }).fill("sigtwo");
    await editor.getByRole("button", { name: "Save" }).click();
    await expect(editor).toBeHidden();
    expect(backend.combos).toHaveLength(12);
  });

  test("an edited combo", async ({ page, backend }) => {
    backend.fail("update_combo", DISK_FULL);
    await page.goto("/");
    await comboRow(page, "Email signature").dblclick();
    const editor = page.getByRole("dialog", { name: "Edit Combo" });
    await editor.getByRole("textbox", { name: "Name" }).fill("Signature");
    await editor.getByRole("button", { name: "Save" }).click();

    await expect(editor.getByRole("alert")).toHaveText(DISK_FULL.message);
    await expect(editor.getByRole("textbox", { name: "Name" })).toHaveValue("Signature");
    await editor.getByRole("button", { name: "Cancel" }).click();
    await expect(comboRow(page, "Email signature")).toBeVisible();
  });

  test("what the form finds out itself", async ({ page, backend }) => {
    await page.goto("/");
    await page.getByRole("button", { name: "New Combo" }).click();
    const editor = page.getByRole("dialog", { name: "Create Combo" });
    await editor.getByRole("textbox", { name: "Keyword" }).fill("a b");
    await editor.getByRole("button", { name: "Save" }).click();

    await expect(editor.getByRole("textbox", { name: "Keyword" })).toHaveAccessibleDescription(
      "Keyword cannot contain spaces",
    );
    await expect(editor.getByRole("textbox", { name: "Snippet" })).toHaveAccessibleDescription(
      "Snippet cannot be empty",
    );
    expect(backend.callsOf("create_combo")).toEqual([]);
  });

  test("a group with a name that exists", async ({ page, backend }) => {
    await page.goto("/");
    await page.getByRole("button", { name: "Add Group" }).click();
    const editor = page.getByRole("dialog", { name: "New Group" });
    await editor.getByRole("textbox", { name: "Name" }).fill("work");
    await editor.getByRole("button", { name: "Save" }).click();

    await expect(editor.getByRole("alert")).toHaveText("A group named 'Work' already exists");
    await expect(editor.getByRole("textbox", { name: "Name" })).toHaveValue("work");
    expect(backend.groups).toHaveLength(4);
  });

  test("the preferences", async ({ page, backend }) => {
    backend.fail("update_preferences", DISK_FULL);
    await page.goto("/");
    await chooseFromMenuBar(page, "File", "Preferences");
    const dialog = page.getByRole("dialog", { name: "Preferences" });
    await dialog.getByRole("checkbox", { name: "Play sound on expansion" }).check();
    await dialog.getByRole("button", { name: "Save" }).click();

    await expect(dialog.getByRole("alert")).toHaveText(DISK_FULL.message);
    await expect(dialog.getByRole("checkbox", { name: "Play sound on expansion" })).toBeChecked();
  });
});

test.describe("actions in the list", () => {
  test("a combo that cannot be deleted stays in the list", async ({ page, backend }) => {
    backend.fail("delete_combo", DISK_FULL);
    await page.goto("/");
    await chooseFromRowMenu(comboRow(page, "Home address"), "Delete");
    await confirm(page, "Delete");

    const alert = page.getByRole("alert");
    await expect(alert).toContainText(DISK_FULL.message);
    await expect(comboRow(page, "Home address")).toBeVisible();
    await alert.getByRole("button", { name: "Dismiss" }).click();
    await expect(alert).toBeHidden();
  });

  test("a copy with the same keyword cannot be switched on", async ({ page }) => {
    await page.goto("/");
    await chooseFromRowMenu(comboRow(page, "Email signature"), "Duplicate");
    const copy = comboRow(page, "Email signature (copy)");
    await enabledBox(copy).click();

    await expect(page.getByRole("alert")).toContainText(
      "Keyword 'mysig' is already used by the combo 'Email signature'",
    );
    await expect(enabledBox(copy)).not.toBeChecked();
  });

  test("a new order of the groups that is not saved is taken back", async ({ page, backend }) => {
    backend.fail("reorder_groups", DISK_FULL);
    await page.goto("/");
    await groupRow(page, "Work").focus();
    await page.keyboard.press("Tab");
    await page.keyboard.press("Space");
    await expect(page.getByRole("status")).toHaveText("Work is at position 2 of 4.");
    await page.keyboard.press("ArrowDown");
    await expect(page.getByRole("status")).toHaveText("Work is at position 3 of 4.");
    await page.keyboard.press("Space");

    await expect(page.getByRole("alert")).toContainText(DISK_FULL.message);
    const rows = page.getByRole("grid", { name: "Groups" }).getByRole("row");
    await expect(rows.nth(2)).toHaveAccessibleName("Work, 4 combos");
  });
});

test.describe("files", () => {
  test("a file that is no library", async ({ page, backend }) => {
    await page.goto("/");
    await chooseFromMenuBar(page, "File", "Import...");
    const dialog = page.getByRole("dialog", { name: "Import Combos" });
    await chooseImportFile(page, "package.json");

    await expect(dialog.getByRole("alert")).toHaveText("Unrecognized import format");
    await expect(dialog.getByRole("button", { name: "Choose File" })).toBeVisible();
    expect(backend.callsOf("import_combos")).toEqual([]);
  });

  test("an import that cannot be saved can be tried again", async ({ page, backend }) => {
    backend.fail("import_combos", DISK_FULL);
    await page.goto("/");
    await chooseFromMenuBar(page, "File", "Import...");
    const dialog = page.getByRole("dialog", { name: "Import Combos" });
    await chooseImportFile(page, "e2e/fixtures/new-combos.json");
    await dialog.getByRole("button", { name: "Import" }).click();
    await expect(dialog.getByRole("alert")).toHaveText(DISK_FULL.message);

    backend.recover("import_combos");
    await dialog.getByRole("button", { name: "Import" }).click();
    await expect(dialog.getByText("Import Complete")).toBeVisible();
    await expect(dialog.getByRole("alert")).toBeHidden();
  });

  test("an export that cannot be written", async ({ page, backend }) => {
    const message = "The export could not be written to /home/alex/Downloads: Permission denied";
    backend.fail("export_combos_to_file", { code: "EXPORT_ERROR", message });
    await page.goto("/");
    await chooseFromMenuBar(page, "File", "Export...");
    const dialog = page.getByRole("dialog", { name: "Export Combos" });
    await dialog.getByRole("button", { name: "Export" }).click();
    await expect(dialog.getByRole("alert")).toHaveText(message);
    await expect(dialog.getByRole("button", { name: "Export" })).toBeEnabled();
  });

  test("a backup that cannot be restored", async ({ page, backend }) => {
    backend.backups = [
      {
        id: "20261201_083000_000",
        timestamp: "2026-12-01T08:30:00Z",
        sizeBytes: 2048,
        combos: [],
        groups: backend.groups,
        preferences: null,
      },
    ];
    const message = "Invalid backup file: missing field `combos` at line 1 column 2";
    backend.fail("restore_backup", { code: "BACKUP_INVALID", message });
    await page.goto("/");
    await chooseFromMenuBar(page, "File", "Backups...");
    const dialog = page.getByRole("dialog", { name: "Backup Manager" });
    await dialog.getByRole("button", { name: /^Restore the backup of / }).click();
    await confirm(page, "Restore");

    await expect(dialog.getByRole("alert")).toHaveText(message);
    await dialog.getByRole("button", { name: "Close" }).last().click();
    await expect(comboRow(page, "Email signature")).toBeVisible();
  });
});

test.describe("other kinds of errors", () => {
  for (const { title, error, shown } of [
    // Tauri itself rejects like this if an argument is wrong.
    { title: "a text", error: "state not managed", shown: "state not managed" },
    {
      title: "an object without a message",
      error: { code: "?" },
      shown: "An unknown error occurred",
    },
  ]) {
    test(title, async ({ page, backend }) => {
      backend.fail("get_all_combos", error);
      await page.goto("/");
      await expect(page.getByRole("alert")).toContainText(shown);
    });
  }
});
