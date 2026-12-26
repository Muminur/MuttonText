// Whether the themes and the layout work at all. There are no comparisons with pictures:
// the fonts are different on every system.
import type { Locator, Page } from "@playwright/test";
import {
  chooseFromMenuBar,
  chooseFromRowMenu,
  chooseImportFile,
  comboGrid,
  comboRow,
  enabledBox,
  groupRow,
} from "../support/app";
import type { FakeBackend } from "../support/fakeBackend";
import { guid, sampleLibrary } from "../support/library";
import { expectNoPageScrollbar, expectToFit, SIZES, themeProblems, THEMES } from "../support/looks";
import { expect, test } from "../support/test";

const WHITE = "rgb(255, 255, 255)";
const GRAY_800 = "rgb(31, 41, 55)";

const toolbar = (page: Page) =>
  page.getByRole("searchbox", { name: "Search combos" }).locator("../..");

for (const { theme, background } of [
  { theme: "light", background: WHITE },
  { theme: "dark", background: GRAY_800 },
] as const) {
  test(`the ${theme} theme of the preferences is used`, async ({ page, backend }) => {
    backend.preferences.theme = theme;
    // The opposite of the preference, which must win
    await page.emulateMedia({ colorScheme: theme === "light" ? "dark" : "light" });
    await page.goto("/");
    await expect(comboRow(page, "Email signature")).toBeVisible();
    await expect(groupRow(page, "Work")).toBeVisible();
    await expect(toolbar(page)).toHaveCSS("background-color", background);
    // Decides about what the browser draws, such as scrollbars, checkboxes and lists
    await expect(toolbar(page)).toHaveCSS("color-scheme", theme);
    expect(await themeProblems(page.locator("#root"))).toEqual([]);

    await page.keyboard.press("Control+,");
    await expect(page.getByRole("dialog", { name: "Preferences" })).toHaveCSS(
      "background-color",
      background,
    );
  });
}

test("the system theme follows the system", async ({ page }) => {
  await page.goto("/");
  await expect(comboRow(page, "Email signature")).toBeVisible();
  await expect(toolbar(page)).toHaveCSS("background-color", WHITE);
  await page.emulateMedia({ colorScheme: "dark" });
  await expect(toolbar(page)).toHaveCSS("background-color", GRAY_800);
});

for (const size of Object.values(SIZES)) {
  test(`the window does not scroll at ${size.width}×${size.height}`, async ({ page, backend }) => {
    // The banner takes some of the room for the list.
    backend.startupWarnings = ["The preferences were damaged. The defaults are used."];
    await page.setViewportSize(size);
    await page.goto("/");
    await expect(comboRow(page, "Birthday wishes")).toBeVisible();
    await expect(page.getByRole("alert")).toBeInViewport({ ratio: 1 });
    for (const name of ["File", "Help", "New Combo", "Add Group"]) {
      await expect(page.getByRole("button", { name })).toBeInViewport({ ratio: 1 });
    }
    await expect(comboGrid(page)).toBeInViewport({ ratio: 1 });
    await expectNoPageScrollbar(page);
  });
}

test.describe("the list of combos", () => {
  const ALL = ["", "Name", "Keyword", "Snippet", "Group", "Last Used", "Enabled"];
  const without = (...hidden: string[]) => ALL.filter((column) => !hidden.includes(column));

  const boxOf = async (locator: Locator) => {
    const box = await locator.boundingBox();
    if (!box) throw new Error("not visible");
    return box;
  };
  /** The parts of the text that is shown in a cell which are cut off */
  const cutOff = (cells: Locator) =>
    cells.evaluateAll((elements) =>
      elements
        .flatMap((element) => [element, ...element.querySelectorAll("*")])
        .filter((element) => element.scrollWidth > element.clientWidth && element.clientWidth > 0)
        .map((element) => element.textContent),
    );
  const column = (page: Page, name: string) =>
    comboGrid(page).locator(`[role=gridcell][aria-colindex="${ALL.indexOf(name) + 1}"]`);
  /** DejaVu Sans is the default on many Linux systems, and Verdana is nearly as wide. */
  const useWideFont = (page: Page) =>
    page.addStyleTag({
      content: 'html { font-family: "DejaVu Sans", Verdana !important; letter-spacing: 0.02em }',
    });
  const setSidebarWidth = (page: Page, width: number) =>
    page.addInitScript((w) => localStorage.setItem("muttontext-sidebar-width", w), String(width));

  for (const { size, columns } of [
    { size: SIZES.large, columns: ALL },
    { size: SIZES.default, columns: without("Group", "Last Used") },
    { size: SIZES.smallest, columns: without("Snippet", "Group", "Last Used") },
  ]) {
    test(`shows the columns that there is room for at ${size.width}×${size.height}`, async ({
      page,
    }) => {
      await page.setViewportSize(size);
      await page.goto("/");
      const row = comboRow(page, "Birthday wishes");
      await expect(row).toBeVisible();
      const headers = comboGrid(page).getByRole("columnheader");
      await expect(headers).toHaveText(columns);

      // What a screen reader hears about the position is right although some are hidden.
      const indexes = columns.map((name) => String(ALL.indexOf(name) + 1));
      const indexesOf = (cells: Locator) =>
        cells.evaluateAll((all) => all.map((cell) => cell.getAttribute("aria-colindex")));
      const cells = row.getByRole("gridcell");
      expect(await indexesOf(headers)).toEqual(indexes);
      expect(await indexesOf(cells)).toEqual(indexes);
      await expect(comboGrid(page)).toHaveAttribute("aria-colcount", String(ALL.length));

      for (let i = 0; i < columns.length; i++) {
        const [header, cell] = [await boxOf(headers.nth(i)), await boxOf(cells.nth(i))];
        expect({ x: cell.x, width: cell.width }).toEqual({ x: header.x, width: header.width });
      }
      for (const name of ["Select", "Enabled"]) {
        await expect(row.getByRole("checkbox", { name })).toBeInViewport({ ratio: 1 });
      }
      expect(await cutOff(headers)).toEqual([]);
      expect(await cutOff(column(page, "Keyword"))).toEqual([]);
      // The descriptions below the names may be cut off, and at the smallest size the names.
      const names = column(page, "Name").locator(":scope > :first-child");
      if (size !== SIZES.smallest) expect(await cutOff(names)).toEqual([]);
    });
  }

  for (const [name, size] of Object.entries(SIZES)) {
    for (const sidebar of [250, 400]) {
      test(`the headers have room at the ${name} size beside a sidebar of ${sidebar} px`, async ({
        page,
      }) => {
        await setSidebarWidth(page, sidebar);
        await page.setViewportSize(size);
        await page.goto("/");
        await useWideFont(page);
        const headers = comboGrid(page).getByRole("columnheader");
        // The arrow behind the name of the column needs some room, too.
        for (const column of ["Name", "Keyword"]) {
          await headers.getByRole("button", { name: column }).click();
          await expect(headers.filter({ hasText: column })).toHaveAttribute("aria-sort", /./);
          expect(await cutOff(headers)).toEqual([]);
          const heights = await headers.evaluateAll((all) => all.map((h) => h.clientHeight));
          expect(Math.max(...heights)).toBeLessThan(30); // one line
        }
      });
    }
  }

  test("can be sorted by a column that there is no room for", async ({ page }) => {
    const names = () =>
      column(page, "Name").evaluateAll((cells) =>
        cells.slice(0, 2).map((cell) => cell.firstElementChild?.textContent),
      );
    const sortBy = async (name: string) => {
      await page.getByRole("button", { name: "Sort by" }).click();
      await page.getByRole("menuitemradio", { name }).click();
    };
    for (const size of [SIZES.default, SIZES.smallest]) {
      await page.setViewportSize(size);
      await page.goto("/");
      await sortBy("Last Used");
      await expect.poll(names).toEqual(["Review approval", "Invoice reminder"]);
      await sortBy("Last Used");
      await expect.poll(names).toEqual(["Email signature", "Today's date"]);
      await page.getByRole("button", { name: "Sort by" }).click();
      const current = page.getByRole("menuitemradio", { name: "Last Used descending" });
      await expect(current).toBeChecked();
      await expect(page.getByRole("menu")).toBeFocused();
      await page.keyboard.press("Escape");
      await expect(page.getByRole("menu")).toBeHidden();
      await sortBy("Keyword");
      await expect.poll(names).toEqual(["Birthday wishes", "Invoice reminder"]);
    }
    // Otherwise, the header of the column does the same.
    await page.setViewportSize(SIZES.large);
    await expect(page.getByRole("button", { name: "Last Used" })).toBeVisible();
    await expect(page.getByRole("button", { name: "Sort by" })).toBeHidden();
  });

  test("the sidebar can be made wider without selecting text", async ({ page }) => {
    await page.setViewportSize(SIZES.smallest);
    await page.goto("/");
    await expect(comboRow(page, "Birthday wishes")).toBeVisible();
    const sidebar = page.getByTestId("sidebar-slot");
    const handle = await boxOf(page.getByTestId("sidebar-resize-handle"));
    await page.mouse.move(handle.x + 1, 200);
    await page.mouse.down();
    await page.mouse.move(600, 210, { steps: 5 });
    await page.mouse.up();
    expect(await page.evaluate(() => String(getSelection()))).toBe("");
    // As wide as it may be, but not at the expense of the list
    expect((await boxOf(sidebar)).width).toBe(256);
    await page.setViewportSize(SIZES.large);
    expect((await boxOf(sidebar)).width).toBe(400);
  });

  test("a long text in Arabic loses its end and not its beginning", async ({ page, backend }) => {
    backend.combos[0].name = "توقيع البريد الإلكتروني الرسمي للشركة مع كل التفاصيل";
    await page.setViewportSize(SIZES.default);
    await page.goto("/");
    const name = page.getByTitle(backend.combos[0].name);
    await expect(name).toHaveCSS("direction", "rtl");
    // The first letter can be seen.
    const start = await name.evaluate((element) => {
      const range = document.createRange();
      range.setStart(element.firstChild!, 0);
      range.setEnd(element.firstChild!, 1);
      return range.getBoundingClientRect().right - element.getBoundingClientRect().right;
    });
    expect(start).toBeLessThanOrEqual(1);
  });

  test("the names of the combos can be read at the default size", async ({ page }) => {
    await page.setViewportSize(SIZES.default);
    await page.goto("/");
    const cells = comboRow(page, "Birthday wishes").getByRole("gridcell");
    await expect(cells.first()).toBeVisible();
    expect((await boxOf(cells.nth(1))).width).toBeGreaterThanOrEqual(
      (await boxOf(cells.nth(2))).width,
    );
  });

  test("a combo can be switched off at the smallest size", async ({ page }) => {
    await setSidebarWidth(page, 400);
    await page.setViewportSize(SIZES.smallest);
    await page.goto("/");
    const box = enabledBox(comboRow(page, "Birthday wishes"));
    await expect(box).toBeInViewport({ ratio: 1 });
    await box.uncheck();
    await expect(box).not.toBeChecked();
  });

  test("long texts end with an ellipsis and are shown by a tooltip", async ({ page, backend }) => {
    const words = "A name that is much longer than its column ".repeat(3).trim();
    const url = `https://example.com/${"path".repeat(25)}`;
    Object.assign(backend.combos[0], { name: words, description: url, keyword: "k".repeat(60) });
    backend.combos[0].snippet = `${words}\n${url}`;
    await page.setViewportSize(SIZES.default);
    await page.goto("/");
    const row = comboRow(page, words);
    await expect(row).toBeVisible();
    for (const text of [words, url, "k".repeat(60)]) {
      await expect(row.getByTitle(text, { exact: true })).toHaveCSS("text-overflow", "ellipsis");
    }
    await expect(row.getByTitle(`${words}\n${url}`)).toBeVisible();
    // One line for each text, as in the other rows
    expect((await boxOf(row)).height).toBeLessThan(80);
    await expect(enabledBox(row)).toBeInViewport({ ratio: 1 });
  });

  test("the rows do not overlap when the width of the window changes", async ({ page }) => {
    await page.goto("/");
    const rows = comboGrid(page).getByRole("row", { name: "keyword: " });
    for (const size of [SIZES.large, SIZES.smallest, SIZES.default, SIZES.large]) {
      await page.setViewportSize(size);
      const gaps = () =>
        rows.evaluateAll((all) => {
          const boxes = all.map((row) => row.getBoundingClientRect());
          return boxes.slice(1).map((box, i) => Math.round(box.top - boxes[i].bottom));
        });
      await expect.poll(async () => [...new Set(await gaps())]).toEqual([0]);
      expect(await rows.count()).toBeGreaterThan(3);
    }
  });
});

test("a long error above the list does not push anything out of the window", async ({
  page,
  backend,
}) => {
  const message = `No room in ${"averylongword".repeat(12)}`;
  backend.fail("toggle_combo", { code: "IO_ERROR", message });
  await page.setViewportSize(SIZES.smallest);
  await page.goto("/");
  await enabledBox(comboRow(page, "Birthday wishes")).click();
  await expect(page.getByRole("alert")).toHaveText(new RegExp(message));
  await expect(page.getByRole("button", { name: "Dismiss" })).toBeInViewport({ ratio: 1 });
  await expect(comboGrid(page)).toBeInViewport({ ratio: 1 });
});

test.describe("menus fit into the window and have the colors of the theme", () => {
  const menuBar = (name: string) => (page: Page) =>
    page.getByRole("navigation", { name: "Main menu" }).getByRole("button", { name }).click();
  const openEditor = (page: Page) => page.getByRole("button", { name: "New Combo" }).click();

  const menus: { name: string; last: string; open: (page: Page) => Promise<void> }[] = [
    { name: "File", last: "Exit", open: menuBar("File") },
    { name: "Combos", last: "Disable All", open: menuBar("Combos") },
    { name: "Groups", last: "New Group", open: menuBar("Groups") },
    { name: "Help", last: "Check for Updates", open: menuBar("Help") },
    {
      name: "Email signature",
      last: "Delete",
      open: (page) => comboRow(page, "Email signature").click({ button: "right" }),
    },
    {
      name: "Move to Group",
      last: "Group 40",
      open: async (page) => {
        await comboRow(page, "Email signature").click({ button: "right" });
        await page.getByRole("menuitem", { name: "Move to Group" }).press("ArrowRight");
      },
    },
    {
      name: "Work",
      last: "Delete",
      open: (page) => groupRow(page, "Work").click({ button: "right" }),
    },
    {
      name: "Insert Variable",
      last: "#{envVar:USER} ",
      open: async (page) => {
        await openEditor(page);
        await page.getByRole("button", { name: "Insert Variable" }).click();
      },
    },
  ];

  for (const { name, last, open } of menus) {
    test(name, async ({ page, backend }) => {
      const [first] = backend.groups;
      for (let i = 1; i <= 40; i++) {
        backend.groups.push({ ...first, id: guid("c", i), name: `Group ${i}`, isDefault: false });
      }
      for (const colorScheme of THEMES) {
        await page.emulateMedia({ colorScheme });
        for (const size of Object.values(SIZES)) {
          await page.setViewportSize(size);
          await page.goto("/");
          await open(page);
          const menu = page.getByRole("menu", { name });
          await expectToFit(menu);
          await expect(menu).toHaveCSS(
            "background-color",
            colorScheme === "dark" ? GRAY_800 : WHITE,
          );
          const items = menu.getByRole("menuitem");
          for (const item of [items.first(), menu.getByRole("menuitem", { name: last })]) {
            await item.scrollIntoViewIfNeeded();
            await expect(item).toBeInViewport({ ratio: 1 });
          }
        }
      }
    });
  }

  for (const size of Object.values(SIZES)) {
    test(`the first variable can be chosen at ${size.width}×${size.height}`, async ({ page }) => {
      await page.setViewportSize(size);
      await page.goto("/");
      await openEditor(page);
      await page.getByRole("button", { name: "Insert Variable" }).click();
      await page.getByRole("menuitem", { name: "#{date} " }).click();
      await expect(page.getByRole("textbox", { name: "Snippet" })).toHaveValue("#{date}");
    });
  }

  test("the list of the groups in the editor", async ({ page, backend }) => {
    const [first] = backend.groups;
    for (let i = 1; i <= 40; i++) {
      backend.groups.push({ ...first, id: guid("c", i), name: `Group ${i}`, isDefault: false });
    }
    for (const colorScheme of THEMES) {
      await page.emulateMedia({ colorScheme });
      for (const size of Object.values(SIZES)) {
        await page.setViewportSize(size);
        await page.goto("/");
        await openEditor(page);
        await page.getByRole("combobox", { name: "Group" }).click();
        await expectToFit(page.getByRole("listbox"));
        await page.getByRole("option", { name: "Group 40" }).click();
        await expect(page.getByRole("combobox", { name: "Group" })).toHaveText("Group 40");
      }
    }
  });
});

test.describe("dialogs show their title and their main button", () => {
  interface Case {
    name: string;
    /** The title, if it is not the name of the test */
    title?: string;
    button: string;
    open: (page: Page) => Promise<void>;
    prepare?: (backend: FakeBackend) => void;
  }
  /** Has no place where a line can end */
  const LONG = "averylongword".repeat(12);
  const button = (page: Page, name: string) =>
    page.getByRole("button", { name, exact: true }).click();
  const chooseFile = async (page: Page, file: Parameters<typeof chooseImportFile>[1]) => {
    await chooseFromMenuBar(page, "File", "Import...");
    await chooseImportFile(page, file);
  };
  const makeBackup = async (page: Page) => {
    await chooseFromMenuBar(page, "File", "Backups...");
    await page.getByRole("button", { name: "Create Backup" }).click();
  };

  const cases: Case[] = [
    {
      name: "Create Combo",
      button: "Save",
      open: async (page) => {
        await button(page, "New Combo");
        await button(page, "Save"); // shows what is missing
        await expect(page.getByText("Snippet cannot be empty")).toBeVisible();
      },
    },
    {
      name: "Edit Combo",
      button: "Save",
      prepare: (backend) =>
        backend.fail("update_combo", { code: "IO_ERROR", message: `No room in ${LONG}` }),
      open: async (page) => {
        await comboRow(page, "Email signature").dblclick();
        await button(page, "Save");
        await expect(page.getByRole("alert")).toBeInViewport({ ratio: 1 });
      },
    },
    {
      name: "Delete Combo",
      button: "Delete",
      prepare: (backend) => (backend.combos[0].name = `Email signature ${LONG}`),
      open: (page) => chooseFromRowMenu(comboRow(page, `Email signature ${LONG}`), "Delete"),
    },
    {
      name: "New Group",
      button: "Save",
      open: async (page) => {
        await chooseFromMenuBar(page, "Groups", "New Group");
        await button(page, "Save"); // shows what is missing
      },
    },
    {
      name: "Edit Group",
      button: "Save",
      open: (page) => chooseFromRowMenu(groupRow(page, "Work"), "Edit"),
    },
    {
      name: "Delete Group",
      button: "Delete",
      open: (page) => chooseFromRowMenu(groupRow(page, "Work"), "Delete"),
    },
    {
      name: "Disable All Combos",
      button: "Disable All",
      open: (page) => chooseFromMenuBar(page, "Combos", "Disable All"),
    },
    {
      name: "Import Combos",
      button: "Choose File",
      open: (page) => chooseFromMenuBar(page, "File", "Import..."),
    },
    {
      name: "Import Combos, the preview with an error",
      title: "Import Combos",
      button: "Import",
      prepare: (backend) =>
        backend.fail("import_combos", { code: "IMPORT_ERROR", message: `No room for ${LONG}` }),
      open: async (page) => {
        const { combos, groups } = sampleLibrary();
        // @ts-expect-error Buffer is a nodejs global
        const buffer = Buffer.from(JSON.stringify({ combos, groups }));
        await chooseFile(page, { name: `${LONG}.json`, mimeType: "application/json", buffer });
        await button(page, "Import");
        await expect(page.getByRole("alert")).toBeVisible();
      },
    },
    {
      name: "Import Combos, the result",
      title: "Import Combos",
      button: "Done",
      open: async (page) => {
        await chooseFile(page, "e2e/fixtures/new-combos.json");
        await button(page, "Import");
      },
    },
    {
      name: "Export Combos",
      button: "Export",
      open: (page) => chooseFromMenuBar(page, "File", "Export..."),
    },
    {
      name: "Export Combos with an error",
      title: "Export Combos",
      button: "Export",
      prepare: (backend) =>
        backend.fail("export_combos_to_file", { code: "IO_ERROR", message: `No room in ${LONG}` }),
      open: async (page) => {
        await chooseFromMenuBar(page, "File", "Export...");
        await button(page, "Export");
        await expect(page.getByRole("alert")).toBeVisible();
      },
    },
    {
      name: "Export Combos, the result",
      title: "Export Combos",
      button: "Done",
      open: async (page) => {
        await chooseFromMenuBar(page, "File", "Export...");
        await button(page, "Export");
      },
    },
    { name: "Backup Manager", button: "Create Backup", open: makeBackup },
    ...["Restore", "Delete"].map((action) => ({
      name: `${action} Backup`,
      button: action,
      open: async (page: Page) => {
        await makeBackup(page);
        await page.getByRole("button", { name: `${action} the backup of` }).click();
      },
    })),
    ...["Behavior", "Appearance", "Shortcuts", "Data", "Updates", "Advanced"].map((tab) => ({
      name: `Preferences, ${tab}`,
      title: "Preferences",
      button: "Save",
      prepare: (backend: FakeBackend) => {
        backend.preferences.excludedApps = ["keepassxc", LONG];
        backend.fail("update_preferences", { code: "IO_ERROR", message: `No room in ${LONG}` });
      },
      open: async (page: Page) => {
        await page.keyboard.press("Control+,");
        await page.getByRole("tab", { name: tab }).click();
        await expect(page.getByRole("heading", { name: tab })).toBeVisible();
        if (tab === "Behavior") {
          await button(page, "Save"); // is refused
          await expect(page.getByRole("alert")).toBeVisible();
        }
      },
    })),
    {
      name: "Reset Preferences",
      button: "Reset",
      open: async (page) => {
        await page.keyboard.press("Control+,");
        await button(page, "Reset to Defaults");
      },
    },
    {
      name: "MuttonText",
      button: "Close",
      open: (page) => chooseFromMenuBar(page, "Help", "About"),
    },
  ];

  for (const { name, title = name, button: main, open, prepare } of cases) {
    test(name, async ({ page, backend }) => {
      prepare?.(backend);
      await page.goto("/");
      await expect(comboRow(page, "Birthday wishes")).toBeVisible();
      await open(page);
      const dialog = page
        .getByRole("dialog", { name: title, exact: true })
        .or(page.getByRole("alertdialog", { name: title, exact: true }));
      for (const colorScheme of THEMES) {
        await page.emulateMedia({ colorScheme });
        for (const size of Object.values(SIZES)) {
          await test.step(`${colorScheme}, ${size.width}×${size.height}`, async () => {
            await page.setViewportSize(size);
            await expectToFit(dialog);
            const heading = dialog.getByRole("heading", { name: title });
            await expect(heading).toBeInViewport({ ratio: 1 });
            const target = dialog.getByRole("button", { name: main, exact: true });
            await expect(target).toBeInViewport({ ratio: 1 });
            await target.click({ trial: true }); // nothing is in front of it
          });
        }
      }
    });
  }

  test("a new version with long release notes", async ({ page, pageLog }) => {
    pageLog.expect(/^request to another host: https:\/\/api\.github\.com\//);
    const url = `https://github.com/Muminur/MuttonText/compare/${"v9.9.8...v9.9.9".repeat(9)}`;
    await page.route("https://api.github.com/**", (route) =>
      route.fulfill({
        headers: { "access-control-allow-origin": "*" },
        json: {
          tag_name: "v9.9.9",
          body: `Changes: ${url}`,
          published_at: "2026-12-20T12:00:00Z",
          html_url: "https://github.com/Muminur/MuttonText/releases/tag/v9.9.9",
          assets: [],
        },
      }),
    );
    await page.goto("/");
    await chooseFromMenuBar(page, "Help", "Check for Updates");
    const dialog = page.getByRole("dialog", { name: "Preferences" });
    await button(page, "Check for Updates");
    const notes = dialog.getByText("Changes: ");
    await expect(notes).toBeVisible();
    for (const colorScheme of THEMES) {
      await page.emulateMedia({ colorScheme });
      for (const size of Object.values(SIZES)) {
        await page.setViewportSize(size);
        await expectToFit(dialog);
        expect(await notes.evaluate((p) => p.scrollWidth - p.clientWidth)).toBe(0);
        const skip = dialog.getByRole("button", { name: "Skip This Version" });
        await skip.scrollIntoViewIfNeeded();
        await expect(skip).toBeInViewport({ ratio: 1 });
      }
    }
  });
});
