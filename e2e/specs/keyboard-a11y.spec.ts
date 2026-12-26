// Everything has to work without a mouse, and every dialog has to say what it is.
import type { Page } from "@playwright/test";
import {
  chooseFromMenuBar,
  chooseFromRowMenu,
  comboGrid,
  comboRow,
  enabledBox,
  groupRow,
} from "../support/app";
import type { FakeBackend } from "../support/fakeBackend";
import { expect, test } from "../support/test";

const searchBox = (page: Page) => page.getByRole("searchbox", { name: "Search combos" });

test("Tab goes through the whole window, with one stop for each list", async ({ page }) => {
  await page.goto("/");
  const row = comboRow(page, "Birthday wishes"); // the first one
  await expect(row).toBeVisible();

  const menu = page.getByRole("navigation", { name: "Main menu" });
  const list = comboGrid(page);
  const stops = [
    menu.getByRole("button", { name: "File" }),
    menu.getByRole("button", { name: "Combos" }),
    menu.getByRole("button", { name: "Groups" }),
    menu.getByRole("button", { name: "Help" }),
    groupRow(page, "All Combos"),
    page.getByRole("button", { name: "Add Group" }),
    searchBox(page),
    page.getByRole("button", { name: "New Combo" }),
    list.getByRole("checkbox", { name: "Select all" }),
    list.getByRole("button", { name: "Name" }),
    list.getByRole("button", { name: "Keyword" }),
    list.getByRole("button", { name: "Last Used" }),
    row,
    row.getByRole("checkbox", { name: "Select" }),
    enabledBox(row),
  ];
  for (const stop of stops) {
    await page.keyboard.press("Tab");
    await expect(stop).toBeFocused();
  }
  for (const stop of stops.reverse().slice(1)) {
    await page.keyboard.press("Shift+Tab");
    await expect(stop).toBeFocused();
  }
});

test("a menu opens, closes and gives the focus back", async ({ page }) => {
  await page.goto("/");
  const file = page.getByRole("button", { name: "File" });
  await file.focus();
  await page.keyboard.press("Enter");
  await expect(page.getByRole("menuitem", { name: "New Combo" })).toBeFocused();
  await page.keyboard.press("ArrowDown");
  await expect(page.getByRole("menuitem", { name: "New Group" })).toBeFocused();
  await page.keyboard.press("End");
  await expect(page.getByRole("menuitem", { name: "Exit" })).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(page.getByRole("menu")).toBeHidden();
  await expect(file).toBeFocused();
});

test.describe("the combo list", () => {
  test("arrow keys, Home and End move the focus", async ({ page }) => {
    await page.goto("/");
    await comboRow(page, "Birthday wishes").focus();
    for (const [key, name] of [
      ["ArrowUp", "Birthday wishes"], // no wrapping
      ["ArrowDown", "Date and time"],
      ["ArrowDown", "Email signature"],
      ["ArrowUp", "Date and time"],
      ["End", "Today's date"],
      ["ArrowDown", "Today's date"],
      ["Home", "Birthday wishes"],
    ]) {
      await page.keyboard.press(key);
      await expect(comboRow(page, name)).toBeFocused();
    }
  });

  test("End goes to a row that has not been rendered yet", async ({ page, backend }) => {
    const [first] = backend.combos;
    backend.combos = Array.from({ length: 1000 }, (_, i) => {
      const number = String(i).padStart(3, "0");
      const id = first.id.slice(0, -3) + number;
      return { ...first, id, name: `Combo ${number}`, keyword: `combo${number}` };
    });
    await page.goto("/");
    await comboRow(page, "Combo 000").focus();
    await page.keyboard.press("End");
    await expect(comboRow(page, "Combo 999")).toBeFocused();
    await expect(comboRow(page, "Combo 999")).toBeInViewport();
    await page.keyboard.press("Home");
    await expect(comboRow(page, "Combo 000")).toBeFocused();
    await expect(comboRow(page, "Combo 000")).toBeInViewport();
  });

  test("Space selects, Enter edits and Escape returns to the row", async ({ page }) => {
    await page.goto("/");
    const row = comboRow(page, "Home address");
    await row.focus();
    await page.keyboard.press("Space");
    await expect(row).toHaveAttribute("aria-selected", "true");
    await page.keyboard.press("Enter");
    const editor = page.getByRole("dialog", { name: "Edit Combo" });
    await expect(editor.getByRole("textbox", { name: "Name" })).toHaveValue("Home address");
    await page.keyboard.press("Escape");
    await expect(editor).toBeHidden();
    await expect(row).toBeFocused();
  });

  test("Delete asks first, with the focus on Cancel", async ({ page, backend }) => {
    await page.goto("/");
    const row = comboRow(page, "Home address");
    await row.focus();
    await page.keyboard.press("Delete");
    const question = page.getByRole("alertdialog", { name: "Delete Combo" });
    await expect(question.getByRole("button", { name: "Cancel" })).toBeFocused();
    await page.keyboard.press("Enter");
    await expect(question).toBeHidden();
    await expect(row).toBeFocused();
    expect(backend.callsOf("delete_combo")).toEqual([]);

    await page.keyboard.press("Delete");
    await page.keyboard.press("Tab");
    await expect(question.getByRole("button", { name: "Delete" })).toBeFocused();
    await page.keyboard.press("Enter");
    await expect(row).toBeHidden();
    await expect(comboRow(page, "Invoice reminder")).toBeFocused(); // took its place
  });

  test("Shift+F10 opens the menu of a row", async ({ page }) => {
    await page.goto("/");
    const row = comboRow(page, "Home address");
    await row.focus();
    await page.keyboard.press("Shift+F10");
    await expect(page.getByRole("menu")).toHaveAccessibleName("Home address, keyword: myaddr");
    await expect(page.getByRole("menuitem", { name: "Edit" })).toBeFocused();
    await page.keyboard.press("ArrowDown");
    await expect(page.getByRole("menuitem", { name: "Duplicate" })).toBeFocused();
    await page.keyboard.press("Escape");
    await expect(page.getByRole("menu")).toBeHidden();
    await expect(row).toBeFocused();
  });
});

test.describe("Ctrl+,", () => {
  test("opens the preferences and Escape gives the focus back", async ({ page }) => {
    await page.goto("/");
    await searchBox(page).focus();
    await page.keyboard.press("Control+,");
    const dialog = page.getByRole("dialog", { name: "Preferences" });
    await expect(dialog).toBeVisible();
    await page.keyboard.press("Control+,"); // still one
    await expect(page.getByRole("dialog")).toHaveCount(1);
    await page.keyboard.press("Escape");
    await expect(dialog).toBeHidden();
    await expect(searchBox(page)).toBeFocused();
  });

  test("is ignored while another dialog is open", async ({ page }) => {
    await page.goto("/");
    await page.getByRole("button", { name: "New Combo" }).click();
    const editor = page.getByRole("dialog", { name: "Create Combo" });
    await editor.getByRole("textbox", { name: "Name" }).fill("Not saved yet");
    await page.keyboard.press("Control+,");
    await expect(page.getByRole("dialog", { name: "Preferences" })).toBeHidden();
    await expect(editor.getByRole("textbox", { name: "Name" })).toBeFocused();
    await expect(editor.getByRole("textbox", { name: "Name" })).toHaveValue("Not saved yet");
  });
});

for (const device of ["keyboard", "mouse"]) {
  test(`typing goes on behind a variable that was inserted with the ${device}`, async ({
    page,
  }) => {
    await page.goto("/");
    await page.getByRole("button", { name: "New Combo" }).click();
    const editor = page.getByRole("dialog", { name: "Create Combo" });
    const snippet = editor.getByRole("textbox", { name: "Snippet" });
    await snippet.fill("Dear ,");
    await snippet.press("ArrowLeft");
    const button = editor.getByRole("button", { name: "Insert Variable" });
    if (device === "keyboard") {
      await button.press("Enter");
      await expect(page.getByRole("menuitem", { name: "#{date} " })).toBeFocused();
      await page.keyboard.press("End");
      await expect(page.getByRole("menuitem", { name: "#{envVar:USER} " })).toBeFocused();
      await page.keyboard.press("Enter");
    } else {
      await button.click();
      await page.getByRole("menuitem", { name: "#{envVar:USER} " }).click();
    }
    await expect(page.getByRole("menu")).toBeHidden();
    await expect(snippet).toBeFocused();
    await page.keyboard.type(" Smith");
    await expect(snippet).toHaveValue("Dear #{envVar:USER} Smith,");
  });
}

test("a variable that replaced some text can be undone", async ({ page, backend }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "New Combo" }).click();
  const editor = page.getByRole("dialog", { name: "Create Combo" });
  const snippet = editor.getByRole("textbox", { name: "Snippet" });
  await snippet.pressSequentially("Dear NAME,");
  await snippet.evaluate((element: HTMLTextAreaElement) => element.setSelectionRange(5, 9));
  await editor.getByRole("button", { name: "Insert Variable" }).click();
  await page.getByRole("menuitem", { name: "#{clipboard} " }).click();
  await expect(snippet).toHaveValue("Dear #{clipboard},");
  await expect(snippet).toBeFocused();
  await page.keyboard.press("ControlOrMeta+z");
  await expect(snippet).toHaveValue("Dear NAME,");
  await page.keyboard.press("ControlOrMeta+Shift+z");
  await expect(snippet).toHaveValue("Dear #{clipboard},");

  // The form knows about it, too.
  await editor.getByRole("textbox", { name: "Keyword" }).fill("dear");
  await editor.getByRole("button", { name: "Save" }).click();
  await expect(editor).toBeHidden();
  expect(backend.callsOf("create_combo")).toMatchObject([{ snippet: "Dear #{clipboard}," }]);
});

test("the menu for variables gives the focus back if nothing is chosen", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "New Combo" }).click();
  const button = page.getByRole("button", { name: "Insert Variable" });
  await button.press("Enter");
  await expect(page.getByRole("menuitem", { name: "#{date} " })).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(page.getByRole("menu")).toBeHidden();
  await expect(button).toBeFocused();
  await expect(page.getByRole("textbox", { name: "Snippet" })).toHaveValue("");
});

test("the tabs of the preferences are switched with the arrow keys", async ({ page }) => {
  await page.goto("/");
  await expect(comboRow(page, "Email signature")).toBeVisible(); // now it listens to the keys
  await page.keyboard.press("Control+,");
  const dialog = page.getByRole("dialog", { name: "Preferences" });
  await dialog.getByRole("tab", { name: "Behavior" }).focus();
  for (const name of ["Appearance", "Shortcuts", "Data", "Updates", "Advanced"]) {
    await page.keyboard.press("ArrowDown");
    await expect(dialog.getByRole("tab", { name })).toBeFocused();
    await expect(dialog.getByRole("tabpanel", { name })).toBeVisible();
  }
});

test.describe("every dialog has a name, keeps the focus inside and gives it back", () => {
  interface Case {
    name: string;
    role: "dialog" | "alertdialog";
    prepare?: (backend: FakeBackend) => void;
    open: (page: Page) => Promise<void>;
    /** What has the focus afterwards */
    opener: (page: Page) => ReturnType<Page["getByRole"]>;
  }
  const button = (name: string) => (page: Page) => page.getByRole("button", { name });
  const fromMenuBar = (menu: string, item: string) => ({
    open: (page: Page) => chooseFromMenuBar(page, menu, item),
    opener: button(menu),
  });
  const fromComboMenu = (item: string) => ({
    open: (page: Page) => chooseFromRowMenu(comboRow(page, "Email signature"), item),
    opener: (page: Page) => comboRow(page, "Email signature"),
  });
  const fromGroupMenu = (item: string) => ({
    open: (page: Page) => chooseFromRowMenu(groupRow(page, "Work"), item),
    opener: (page: Page) => groupRow(page, "Work"),
  });

  const cases: Case[] = [
    { name: "Create Combo", role: "dialog", ...fromMenuBar("File", "New Combo") },
    { name: "Edit Combo", role: "dialog", ...fromComboMenu("Edit") },
    { name: "Delete Combo", role: "alertdialog", ...fromComboMenu("Delete") },
    { name: "New Group", role: "dialog", ...fromMenuBar("Groups", "New Group") },
    { name: "Edit Group", role: "dialog", ...fromGroupMenu("Edit") },
    { name: "Delete Group", role: "alertdialog", ...fromGroupMenu("Delete") },
    { name: "Import Combos", role: "dialog", ...fromMenuBar("File", "Import...") },
    { name: "Export Combos", role: "dialog", ...fromMenuBar("File", "Export...") },
    { name: "Backup Manager", role: "dialog", ...fromMenuBar("File", "Backups...") },
    { name: "Preferences", role: "dialog", ...fromMenuBar("File", "Preferences") },
    { name: "Disable All Combos", role: "alertdialog", ...fromMenuBar("Combos", "Disable All") },
    { name: "MuttonText", role: "dialog", ...fromMenuBar("Help", "About") },
    {
      name: "Reset Preferences",
      role: "alertdialog",
      open: async (page) => {
        await page.keyboard.press("Control+,");
        await page.getByRole("button", { name: "Reset to Defaults" }).click();
      },
      opener: button("Reset to Defaults"),
    },
    ...["Restore", "Delete"].map(
      (action): Case => ({
        name: `${action} Backup`,
        role: "alertdialog",
        prepare: (backend) => {
          const { combos, groups, preferences } = backend;
          const timestamp = "2026-12-01T08:30:00Z";
          const id = "20261201_083000_000";
          backend.backups = [{ id, timestamp, sizeBytes: 2048, combos, groups, preferences }];
        },
        open: async (page) => {
          await chooseFromMenuBar(page, "File", "Backups...");
          await button(`${action} the backup of`)(page).click();
        },
        opener: button(`${action} the backup of`),
      }),
    ),
  ];

  for (const { name, role, prepare, open, opener } of cases) {
    test(name, async ({ page, backend }) => {
      prepare?.(backend);
      await page.goto("/");
      await expect(comboRow(page, "Email signature")).toBeVisible(); // now it listens to the keys
      await open(page);
      const dialog = page.getByRole(role, { name, exact: true });
      await expect(dialog).toBeVisible();
      await expect(dialog).toHaveAccessibleDescription(/\w/);

      const hasFocus = () => dialog.evaluate((node) => node.contains(document.activeElement));
      await expect.poll(hasFocus).toBe(true);
      for (const key of ["Shift+Tab", "Tab", "Tab"]) {
        await page.keyboard.press(key);
        expect(await hasFocus()).toBe(true);
      }

      await page.keyboard.press("Escape");
      await expect(dialog).toBeHidden();
      await expect(opener(page)).toBeFocused();
    });
  }
});
