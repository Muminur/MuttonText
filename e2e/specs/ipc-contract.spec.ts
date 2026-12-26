// The API of this app are its Tauri commands: which ones the frontend sends for what the
// user does, with which arguments, and that it shows what the backend answers.
import type { Page } from "@playwright/test";
import {
  chooseFromMenuBar,
  chooseFromRowMenu,
  chooseImportFile,
  comboGrid,
  comboRow,
  confirm,
  enabledBox,
  groupGrid,
  groupRow,
} from "../support/app";
import type { FakeBackend } from "../support/fakeBackend";
import { defaultPreferences, GROUP_IDS, sampleLibrary } from "../support/library";
import { expect, test } from "../support/test";

const READING = /^(get_|list_|preview_|check_|plugin:app\|version$)/;

/** The calls that change something, which are the ones that must not come unasked */
const changes = (backend: FakeBackend) =>
  backend.calls.filter((call) => !READING.test(call.command));

const idOf = (backend: FakeBackend, name: string) =>
  backend.combos.find((combo) => combo.name === name)?.id;

test("only reads at the start", async ({ page, backend }) => {
  await page.goto("/");
  await expect(comboRow(page, "Email signature")).toBeVisible();
  await expect(groupRow(page, "Work")).toBeVisible();

  const commands = () => [...new Set(backend.calls.map((call) => call.command))].sort();
  await expect
    .poll(commands)
    .toEqual([
      "check_accessibility",
      "get_all_combos",
      "get_all_groups",
      "get_preferences",
      "get_startup_warnings",
      "plugin:app|version",
    ]);
  for (const { args } of backend.calls) expect(args).toEqual({});
});

test("searching, sorting and selecting stay in the frontend", async ({ page, backend }) => {
  await page.goto("/");
  await expect(comboRow(page, "Email signature")).toBeVisible();
  const before = backend.calls.length;

  await groupRow(page, "Work").click();
  await page.getByRole("searchbox", { name: "Search combos" }).fill("mail");
  await expect(comboRow(page, "Meeting notes")).toBeHidden();
  await page.getByRole("button", { name: "Keyword" }).click();
  await comboRow(page, "Email signature").click();
  await expect(comboRow(page, "Email signature")).toHaveAttribute("aria-selected", "true");

  const calls = backend.calls.slice(before).map((call) => call.command);
  expect(calls.filter((command) => command !== "get_startup_warnings")).toEqual([]);
});

test.describe("combos", () => {
  test("create", async ({ page, backend }) => {
    await page.goto("/");
    await page.getByRole("button", { name: "New Combo" }).click();
    const editor = page.getByRole("dialog", { name: "Create Combo" });
    await editor.getByRole("textbox", { name: "Name" }).fill("Shipping info");
    await editor.getByRole("textbox", { name: "Description" }).fill("For parcels");
    await editor.getByRole("textbox", { name: "Keyword" }).fill(";ship");
    await expect(editor.getByRole("status")).toContainText("will not expand it");
    await editor.getByRole("textbox", { name: "Keyword" }).fill("ship");
    await expect(editor.getByRole("status")).toBeHidden();
    await editor.getByRole("textbox", { name: "Snippet" }).fill("Sent to ");
    await editor.getByRole("button", { name: "Insert Variable" }).click();
    await page.getByRole("menuitem", { name: "#{clipboard}" }).click();
    await expect(editor.getByRole("textbox", { name: "Snippet" })).toHaveValue(
      "Sent to #{clipboard}",
    );
    await editor.getByRole("combobox", { name: "Group" }).click();
    await page.getByRole("option", { name: "Personal" }).click();
    await editor.getByRole("radio", { name: "Loose" }).check();
    await editor.getByRole("checkbox", { name: "Case Sensitive" }).check();
    await editor.getByRole("checkbox", { name: "Enabled" }).uncheck();
    expect(changes(backend)).toEqual([]);
    await editor.getByRole("button", { name: "Save" }).click();

    await expect(editor).toBeHidden();
    const row = comboRow(page, "Shipping info");
    await expect(row.getByRole("gridcell").nth(1)).toContainText("For parcels");
    await expect(row.getByRole("gridcell").nth(4)).toHaveText("Personal");
    await expect(enabledBox(row)).not.toBeChecked();
    await expect(groupRow(page, "Personal")).toHaveAccessibleName("Personal, 4 combos");
    expect(changes(backend)).toEqual([
      {
        command: "create_combo",
        args: {
          name: "Shipping info",
          description: "For parcels",
          keyword: "ship",
          snippet: "Sent to #{clipboard}",
          groupId: GROUP_IDS.personal,
          matchingMode: "loose",
          caseSensitive: true,
          enabled: false,
        },
      },
    ]);
    expect(backend.callsOf("get_keyword_warning")).toContainEqual({ keyword: ";ship" });
  });

  test("create with the defaults from the preferences", async ({ page, backend }) => {
    backend.preferences.defaultMatchingMode = "loose";
    backend.preferences.defaultCaseSensitive = true;
    await page.goto("/");
    await groupRow(page, "Code").click();
    await page.getByRole("button", { name: "New Combo" }).click();
    const editor = page.getByRole("dialog", { name: "Create Combo" });
    await editor.getByRole("textbox", { name: "Keyword" }).fill("fixme");
    await editor.getByRole("textbox", { name: "Snippet" }).fill("Please fix this");
    await editor.getByRole("button", { name: "Save" }).click();

    await expect(comboRow(page, "Unnamed")).toBeVisible();
    expect(backend.callsOf("create_combo")).toEqual([
      {
        name: "",
        description: "",
        keyword: "fixme",
        snippet: "Please fix this",
        groupId: GROUP_IDS.code,
        matchingMode: "loose",
        caseSensitive: true,
        enabled: true,
      },
    ]);
  });

  test("edit", async ({ page, backend }) => {
    const { id, name, description, matchingMode, caseSensitive } = backend.combos[0];
    await page.goto("/");
    await comboRow(page, name).dblclick();
    const editor = page.getByRole("dialog", { name: "Edit Combo" });
    await expect(editor.getByRole("textbox", { name: "Name" })).toHaveValue(name);
    await expect(editor.getByRole("combobox", { name: "Group" })).toHaveText("Work");
    await editor.getByRole("textbox", { name: "Keyword" }).fill("newsig");
    await editor.getByRole("textbox", { name: "Snippet" }).fill("Kind regards, Alex");
    await editor.getByRole("button", { name: "Save" }).click();

    await expect(editor).toBeHidden();
    const cells = comboRow(page, name).getByRole("gridcell");
    await expect(cells.nth(2)).toHaveText("newsig");
    await expect(cells.nth(3)).toHaveText("Kind regards, Alex");
    expect(changes(backend)).toEqual([
      {
        command: "update_combo",
        args: {
          id,
          name,
          description,
          keyword: "newsig",
          snippet: "Kind regards, Alex",
          groupId: GROUP_IDS.work,
          matchingMode,
          caseSensitive,
          enabled: true,
        },
      },
    ]);
  });

  test("cancel an edit", async ({ page, backend }) => {
    await page.goto("/");
    await chooseFromRowMenu(comboRow(page, "Email signature"), "Edit");
    const editor = page.getByRole("dialog", { name: "Edit Combo" });
    await editor.getByRole("textbox", { name: "Name" }).fill("Something else");
    await editor.getByRole("button", { name: "Cancel" }).click();

    await expect(editor).toBeHidden();
    await expect(comboRow(page, "Email signature")).toBeVisible();
    expect(changes(backend)).toEqual([]);
  });

  test("switch off and on in the list", async ({ page, backend }) => {
    const id = idOf(backend, "Phone number");
    await page.goto("/");
    const row = comboRow(page, "Phone number");
    await enabledBox(row).click();
    await expect(enabledBox(row)).not.toBeChecked();
    await chooseFromRowMenu(row, "Enable");
    await expect(enabledBox(row)).toBeChecked();
    expect(changes(backend)).toEqual([
      { command: "toggle_combo", args: { id } },
      { command: "toggle_combo", args: { id } },
    ]);
  });

  test("duplicate", async ({ page, backend }) => {
    const id = idOf(backend, "Home address");
    await page.goto("/");
    await chooseFromRowMenu(comboRow(page, "Home address"), "Duplicate");

    const copy = comboRow(page, "Home address (copy)");
    await expect(copy).toBeVisible();
    await expect(enabledBox(copy)).not.toBeChecked();
    await expect(groupRow(page, "Personal")).toHaveAccessibleName("Personal, 4 combos");
    expect(changes(backend)).toEqual([{ command: "duplicate_combo", args: { id } }]);
  });

  test("delete, but only after a confirmation", async ({ page, backend }) => {
    const id = idOf(backend, "Birthday wishes");
    await page.goto("/");
    const row = comboRow(page, "Birthday wishes");
    await chooseFromRowMenu(row, "Delete");
    await expect(
      page.getByRole("alertdialog", { name: "Delete Combo" }),
    ).toHaveAccessibleDescription(
      "Are you sure you want to delete “Birthday wishes”? This action cannot be undone.",
    );
    await confirm(page, "Cancel");
    await expect(row).toBeVisible();
    expect(changes(backend)).toEqual([]);

    await chooseFromRowMenu(row, "Delete");
    await confirm(page, "Delete");
    await expect(row).toBeHidden();
    await expect(groupRow(page, "Personal")).toHaveAccessibleName("Personal, 2 combos");
    expect(changes(backend)).toEqual([{ command: "delete_combo", args: { id } }]);
  });

  test("move to another group", async ({ page, backend }) => {
    const id = idOf(backend, "Today's date");
    await page.goto("/");
    const row = comboRow(page, "Today's date");
    await chooseFromRowMenu(row, "Move to Group");
    await expect(page.getByRole("menuitem", { name: "Default" })).toBeDisabled();
    await page.getByRole("menuitem", { name: "Work" }).click();

    await expect(row.getByRole("gridcell").nth(4)).toHaveText("Work");
    await expect(groupRow(page, "Work")).toHaveAccessibleName("Work, 5 combos");
    await expect(groupRow(page, "Default")).toHaveAccessibleName("Default, 1 combo");
    expect(changes(backend)).toEqual([
      { command: "move_combo_to_group", args: { comboId: id, groupId: GROUP_IDS.work } },
    ]);
    expect(backend.callsOf("get_combo")).toEqual([{ id }]);
  });

  test("disable all, but only after a confirmation", async ({ page, backend }) => {
    const ids = backend.combos.filter((combo) => combo.enabled).map((combo) => combo.id);
    await page.goto("/");
    await chooseFromMenuBar(page, "Combos", "Disable All");
    const question = page.getByRole("alertdialog", { name: "Disable All Combos" });
    await expect(question).toHaveAccessibleDescription(/^This switches off 9 combos\./);
    await confirm(page, "Cancel");
    await expect(question).toBeHidden();
    expect(changes(backend)).toEqual([]);

    await chooseFromMenuBar(page, "Combos", "Disable All");
    await confirm(page, "Disable All");
    await expect(enabledBox(comboGrid(page)).and(page.locator(":checked"))).toHaveCount(0);
    expect(changes(backend)).toEqual([
      { command: "set_combos_enabled", args: { ids, enabled: false } },
    ]);
  });

  test("enable all, except for those that the backend refuses", async ({ page, backend }) => {
    const disabled = backend.combos.filter((combo) => !combo.enabled);
    const refused = { ...backend.combos[0], id: disabled[0].id, name: "Old signature" };
    refused.enabled = false;
    backend.combos = backend.combos.map((combo) => (combo.id === refused.id ? refused : combo));
    await page.goto("/");
    await chooseFromMenuBar(page, "Combos", "Enable All");

    await expect(enabledBox(comboRow(page, "Review approval"))).toBeChecked();
    await expect(enabledBox(comboRow(page, "Old signature"))).not.toBeChecked();
    await expect(page.getByRole("alert")).toContainText(
      "1 combo could not be enabled: mysig (Keyword 'mysig' is already used by the combo 'Email signature').",
    );
    expect(changes(backend)).toEqual([
      {
        command: "set_combos_enabled",
        args: { ids: disabled.map((combo) => combo.id), enabled: true },
      },
    ]);
  });
});

test.describe("groups", () => {
  test("create", async ({ page, backend }) => {
    await page.goto("/");
    await page.getByRole("button", { name: "Add Group" }).click();
    const editor = page.getByRole("dialog", { name: "New Group" });
    await editor.getByRole("textbox", { name: "Name" }).fill("Travel");
    await editor.getByRole("textbox", { name: "Description" }).fill("Bookings");
    await editor.getByRole("button", { name: "Save" }).click();

    await expect(editor).toBeHidden();
    await expect(groupRow(page, "Travel")).toHaveAccessibleName("Travel, 0 combos");
    await expect(groupRow(page, "Travel")).toContainText("Bookings");
    expect(changes(backend)).toEqual([
      { command: "create_group", args: { name: "Travel", description: "Bookings", enabled: true } },
    ]);
  });

  test("rename", async ({ page, backend }) => {
    await page.goto("/");
    await chooseFromRowMenu(groupRow(page, "Code"), "Edit");
    const editor = page.getByRole("dialog", { name: "Edit Group" });
    await expect(editor.getByRole("textbox", { name: "Description" })).toHaveValue(
      "Reviews and Markdown",
    );
    await editor.getByRole("textbox", { name: "Name" }).fill("Development");
    await editor.getByRole("button", { name: "Save" }).click();

    await expect(groupRow(page, "Development")).toHaveAccessibleName("Development, 2 combos");
    await expect(comboRow(page, "Markdown link").getByRole("gridcell").nth(4)).toHaveText(
      "Development",
    );
    expect(changes(backend)).toEqual([
      {
        command: "update_group",
        args: {
          id: GROUP_IDS.code,
          name: "Development",
          description: "Reviews and Markdown",
          enabled: true,
        },
      },
    ]);
  });

  test("switch off", async ({ page, backend }) => {
    await page.goto("/");
    await chooseFromRowMenu(groupRow(page, "Work"), "Disable");

    await expect(groupRow(page, "Work")).toHaveAccessibleName("Work, 4 combos, disabled");
    // The combos keep their own state
    await expect(enabledBox(comboRow(page, "Email signature"))).toBeChecked();
    await expect(comboRow(page, "Email signature")).toHaveAttribute(
      "title",
      "Inactive because its group is disabled",
    );
    expect(changes(backend)).toEqual([{ command: "toggle_group", args: { id: GROUP_IDS.work } }]);
  });

  test("delete, after saying where the combos go", async ({ page, backend }) => {
    await page.goto("/");
    await chooseFromRowMenu(groupRow(page, "Personal"), "Delete");
    await expect(
      page.getByRole("alertdialog", { name: "Delete Group" }),
    ).toHaveAccessibleDescription(
      "Delete the group “Personal”? Its 3 combos move to the group “Default”.",
    );
    await confirm(page, "Cancel");
    await expect(groupRow(page, "Personal")).toBeVisible();
    expect(changes(backend)).toEqual([]);

    await chooseFromRowMenu(groupRow(page, "Personal"), "Delete");
    await confirm(page, "Delete");
    await expect(groupRow(page, "Personal")).toBeHidden();
    await expect(groupRow(page, "Default")).toHaveAccessibleName("Default, 5 combos");
    await expect(comboRow(page, "Home address").getByRole("gridcell").nth(4)).toHaveText("Default");
    expect(changes(backend)).toEqual([
      { command: "delete_group", args: { id: GROUP_IDS.personal } },
    ]);
  });

  test("the default group cannot be deleted", async ({ page }) => {
    await page.goto("/");
    await groupRow(page, "Default").click({ button: "right" });
    await expect(page.getByRole("menuitem", { name: "Delete" })).toBeDisabled();
  });

  test("reorder with the keyboard", async ({ page, backend }) => {
    await page.goto("/");
    // Only the row with the focus has its controls in the tab order.
    await groupRow(page, "Work").focus();
    await page.keyboard.press("Tab");
    await expect(page.getByRole("button", { name: "Move Work" })).toBeFocused();
    const announcement = page.getByRole("status");
    await page.keyboard.press("Space");
    await expect(announcement).toHaveText("Work is at position 2 of 4.");
    await page.keyboard.press("ArrowDown");
    await expect(announcement).toHaveText("Work is at position 3 of 4.");
    await page.keyboard.press("Space");
    await expect(announcement).toHaveText("Work was put at position 3 of 4.");

    const { work, personal, code } = GROUP_IDS;
    const rows = groupGrid(page).getByRole("row");
    await expect(rows.nth(2)).toHaveAccessibleName("Personal, 3 combos");
    await expect(rows.nth(3)).toHaveAccessibleName("Work, 4 combos");
    expect(changes(backend)).toEqual([
      { command: "reorder_groups", args: { ids: [GROUP_IDS.default, personal, work, code] } },
    ]);
  });
});

test.describe("preferences", () => {
  const openPreferences = async (page: Page) => {
    await chooseFromMenuBar(page, "File", "Preferences");
    return page.getByRole("dialog", { name: "Preferences" });
  };

  test("save", async ({ page, backend }) => {
    await page.goto("/");
    const dialog = await openPreferences(page);
    await dialog.getByRole("checkbox", { name: "Play sound on expansion" }).check();
    await dialog.getByRole("combobox", { name: "Default matching mode" }).selectOption("loose");
    await dialog.getByRole("tab", { name: "Appearance" }).click();
    await dialog.getByRole("button", { name: "dark" }).click();
    await dialog.getByRole("tab", { name: "Data" }).click();
    await dialog.getByRole("spinbutton", { name: "Maximum backups to keep" }).fill("25");
    await dialog.getByRole("tab", { name: "Advanced" }).click();
    await dialog.getByRole("combobox", { name: "Paste method" }).selectOption("simulateKeystrokes");
    await dialog.getByRole("textbox", { name: "Excluded applications" }).fill("keepassxc");
    await dialog.getByRole("button", { name: "Add" }).click();
    await expect(dialog.getByRole("listitem")).toContainText("keepassxc");
    expect(changes(backend)).toEqual([]);
    await dialog.getByRole("button", { name: "Save" }).click();

    await expect(dialog).toBeHidden();
    await expect(page.locator("html")).toHaveClass("dark");
    expect(changes(backend)).toEqual([
      {
        command: "update_preferences",
        args: {
          preferences: {
            ...defaultPreferences(),
            playSound: true,
            defaultMatchingMode: "loose",
            theme: "dark",
            maxBackups: 25,
            pasteMethod: "simulateKeystrokes",
            excludedApps: ["keepassxc"],
          },
        },
      },
    ]);
    expect(backend.callsOf("get_engine_status")).toContainEqual({});
  });

  test("cancel", async ({ page, backend }) => {
    await page.goto("/");
    const dialog = await openPreferences(page);
    await dialog.getByRole("tab", { name: "Appearance" }).click();
    await dialog.getByRole("button", { name: "dark" }).click();
    await expect(page.locator("html")).toHaveClass("dark"); // a preview
    await dialog.getByRole("button", { name: "Cancel" }).click();

    await expect(dialog).toBeHidden();
    await expect(page.locator("html")).not.toHaveClass("dark");
    expect(changes(backend)).toEqual([]);
  });

  test("reset, but only after a confirmation", async ({ page, backend }) => {
    backend.preferences = { ...backend.preferences, playSound: true, theme: "dark" };
    await page.goto("/");
    const dialog = await openPreferences(page);
    const sound = dialog.getByRole("checkbox", { name: "Play sound on expansion" });
    await expect(sound).toBeChecked();
    await dialog.getByRole("button", { name: "Reset to Defaults" }).click();
    await expect(
      page.getByRole("alertdialog", { name: "Reset Preferences" }),
    ).toHaveAccessibleDescription(/including the excluded applications\? .* cannot be undone/);
    await confirm(page, "Cancel");
    await expect(sound).toBeChecked();
    expect(changes(backend)).toEqual([]);

    await dialog.getByRole("button", { name: "Reset to Defaults" }).click();
    await confirm(page, "Reset");
    await expect(sound).not.toBeChecked();
    await expect(page.locator("html")).not.toHaveClass("dark");
    expect(changes(backend)).toEqual([{ command: "reset_preferences", args: {} }]);
  });
});

test.describe("files", () => {
  for (const [label, format, file] of [
    ["MuttonText JSON", "muttonTextJson", "muttontext-export.json"],
    ["Cheatsheet CSV", "cheatsheetCsv", "muttontext-export.csv"],
  ]) {
    test(`export as ${label}`, async ({ page, backend }) => {
      await page.goto("/");
      await chooseFromMenuBar(page, "File", "Export...");
      const dialog = page.getByRole("dialog", { name: "Export Combos" });
      await dialog.getByRole("radio", { name: label }).check();
      await dialog.getByRole("button", { name: "Export" }).click();

      await expect(dialog.getByRole("status")).toContainText(
        `Saved to /home/alex/Downloads/${file}`,
      );
      await dialog.getByRole("button", { name: "Done" }).click();
      await expect(dialog).toBeHidden();
      expect(changes(backend)).toEqual([{ command: "export_combos_to_file", args: { format } }]);
    });
  }

  // The file has a combo with the keyword of "Email signature" and one that is new.
  for (const { option, value, imported, skipped, names } of [
    {
      option: "Skip duplicates",
      value: "skip",
      imported: 1,
      skipped: 1,
      names: ["Email signature", "Ticket received"],
    },
    {
      option: "Overwrite existing",
      value: "overwrite",
      imported: 2,
      skipped: 0,
      names: ["Imported signature", "Ticket received"],
    },
    {
      option: "Rename imported",
      value: "rename",
      imported: 2,
      skipped: 0,
      names: ["Email signature", "Imported signature", "Ticket received"],
    },
  ]) {
    test(`import and ${value} what is there already`, async ({ page, backend }) => {
      await page.goto("/");
      await chooseFromMenuBar(page, "File", "Import...");
      const dialog = page.getByRole("dialog", { name: "Import Combos" });
      await chooseImportFile(page, "e2e/fixtures/new-combos.json");
      await expect(dialog.getByText("new-combos.json")).toBeVisible();
      await expect(dialog.getByText("MuttonText JSON")).toBeVisible();
      expect(changes(backend)).toEqual([]);

      await dialog.getByRole("combobox", { name: "Conflict Resolution" }).selectOption(option);
      await dialog.getByRole("button", { name: "Import" }).click();
      await expect(dialog.getByText("Import Complete")).toBeVisible();
      await expect(dialog.getByText("Imported").locator("..")).toHaveText(`${imported}Imported`);
      await expect(dialog.getByText("Skipped").locator("..")).toHaveText(`${skipped}Skipped`);
      await dialog.getByRole("button", { name: "Done" }).click();

      await expect(groupRow(page, "Support")).toBeVisible();
      for (const name of names) await expect(comboRow(page, name)).toBeVisible();
      await expect(groupRow(page, "All Combos")).toHaveAccessibleName(
        `All Combos, ${backend.combos.length} combos`,
      );

      const [{ content }] = backend.callsOf("preview_import");
      expect(JSON.parse(content as string)).toMatchObject({
        combos: [{ keyword: "mysig" }, { keyword: "ticket" }],
      });
      expect(changes(backend)).toEqual([
        {
          command: "import_combos",
          args: { content, format: "muttonTextJson", conflictResolution: value },
        },
      ]);
    });
  }
});

test.describe("backups", () => {
  test("create and delete", async ({ page, backend }) => {
    await page.goto("/");
    await chooseFromMenuBar(page, "File", "Backups...");
    const dialog = page.getByRole("dialog", { name: "Backup Manager" });
    await expect(dialog.getByText("No backups found.")).toBeVisible();
    await dialog.getByRole("button", { name: "Create Backup" }).click();
    await expect(dialog.getByText("11 combos")).toBeVisible();
    expect(changes(backend)).toEqual([{ command: "create_backup", args: {} }]);

    const [{ id }] = backend.backups;
    await dialog.getByRole("button", { name: /^Delete the backup of / }).click();
    await expect(page.getByRole("alertdialog", { name: "Delete Backup" })).toBeVisible();
    await confirm(page, "Delete");
    await expect(dialog.getByText("No backups found.")).toBeVisible();
    expect(changes(backend).slice(1)).toEqual([
      { command: "delete_backup", args: { backupId: id } },
    ]);
  });

  test("restore, but only after a confirmation", async ({ page, backend }) => {
    const { combos, groups } = sampleLibrary();
    const id = "20261201_083000_000";
    backend.backups = [
      {
        id,
        timestamp: "2026-12-01T08:30:00Z",
        sizeBytes: 2048,
        combos: [{ ...combos[0], name: "Signature from December" }],
        groups: groups.slice(0, 2),
        preferences: { ...defaultPreferences(), theme: "dark" },
      },
    ];
    await page.goto("/");
    await groupRow(page, "Code").click(); // does not exist in the backup
    await chooseFromMenuBar(page, "File", "Backups...");
    const dialog = page.getByRole("dialog", { name: "Backup Manager" });
    const restore = dialog.getByRole("button", {
      name: "Restore the backup of 12/1/2026, 8:30:00 AM",
    });
    await restore.click();
    await expect(
      page.getByRole("alertdialog", { name: "Restore Backup" }),
    ).toHaveAccessibleDescription(/Current data will be replaced; it is backed up first\./);
    await confirm(page, "Cancel");
    expect(changes(backend)).toEqual([]);

    await restore.click();
    await confirm(page, "Restore");
    await expect(dialog.getByRole("status")).toHaveText(
      "Restored 1 combo in 2 groups and your preferences.",
    );
    await expect(dialog.getByText("11 combos")).toBeVisible(); // what was replaced
    await expect(page.locator("html")).toHaveClass("dark");
    await dialog.getByRole("button", { name: "Close" }).last().click();
    await expect(comboRow(page, "Signature from December")).toBeVisible();
    await expect(comboRow(page, "Email signature")).toBeHidden();
    await expect(groupRow(page, "Code")).toBeHidden();
    expect(changes(backend)).toEqual([{ command: "restore_backup", args: { backupId: id } }]);
  });
});

test("check for updates and skip one", async ({ page, backend, pageLog }) => {
  // The only thing that the app fetches from the network
  pageLog.expect(/^request to another host: https:\/\/api\.github\.com\//);
  const releaseUrl = "https://github.com/Muminur/MuttonText/releases/tag/v9.9.9";
  await page.route("https://api.github.com/**", (route) =>
    route.fulfill({
      headers: { "access-control-allow-origin": "*" },
      json: {
        tag_name: "v9.9.9",
        body: "Many improvements",
        published_at: "2026-12-20T12:00:00Z",
        html_url: releaseUrl,
        assets: [],
      },
    }),
  );
  await page.goto("/");
  await chooseFromMenuBar(page, "Help", "Check for Updates");
  const dialog = page.getByRole("dialog", { name: "Preferences" });
  await expect(dialog.getByRole("tab", { name: "Updates" })).toHaveAttribute(
    "aria-selected",
    "true",
  );
  await dialog.getByRole("button", { name: "Check for Updates" }).click();
  await expect(dialog.getByText("Version 9.9.9 is available")).toBeVisible();
  await dialog.getByRole("button", { name: "View Release Notes" }).click();
  await dialog.getByRole("button", { name: "Skip This Version" }).click();
  await expect(dialog.getByRole("status")).toHaveText("You skipped version 9.9.9.");

  expect(backend.callsOf("check_for_updates")).toEqual([
    {
      latest: {
        version: "9.9.9",
        releaseUrl,
        releaseNotes: "Many improvements",
        publishedAt: "2026-12-20T12:00:00Z",
      },
    },
  ]);
  expect(changes(backend)).toEqual([
    { command: "plugin:opener|open_url", args: { url: releaseUrl } },
    { command: "skip_update_version", args: { version: "9.9.9" } },
  ]);
});

test("exit closes the window", async ({ page, backend }) => {
  await page.goto("/");
  await chooseFromMenuBar(page, "File", "Exit");
  await expect
    .poll(() => changes(backend))
    .toEqual([{ command: "plugin:window|close", args: { label: "main" } }]);
});
