// Whether the themes and the layout work at all. There are no comparisons with pictures:
// the fonts are different on every system.
import type { Page } from "@playwright/test";
import { comboRow, enabledBox, groupRow } from "../support/app";
import { expect, test } from "../support/test";

const WHITE = "rgb(255, 255, 255)";
const GRAY_800 = "rgb(31, 41, 55)";

/** The default and the smallest size of the window, see tauri.conf.json */
const DEFAULT_SIZE = { width: 900, height: 680 };
const SMALLEST_SIZE = { width: 640, height: 480 };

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

for (const size of [{ width: 1280, height: 800 }, DEFAULT_SIZE, SMALLEST_SIZE]) {
  test(`the window does not scroll at ${size.width}×${size.height}`, async ({ page }) => {
    await page.setViewportSize(size);
    await page.goto("/");
    await expect(comboRow(page, "Birthday wishes")).toBeVisible();
    for (const name of ["File", "Help", "New Combo", "Add Group"]) {
      await expect(page.getByRole("button", { name })).toBeInViewport({ ratio: 1 });
    }
    const { width, height } = await page.evaluate(() => ({
      width: document.documentElement.scrollWidth,
      height: document.documentElement.scrollHeight,
    }));
    expect({ width, height }).toEqual(size);
  });
}

test("the names of the combos can be read at the default size", async ({ page }) => {
  // Application bug: the fixed columns of `COLUMNS` in ComboItem.tsx take 480 px, which
  // leaves about 50 px each for "Name" and "Snippet". The words are broken in the middle.
  test.fail();
  await page.setViewportSize(DEFAULT_SIZE);
  await page.goto("/");
  const cells = comboRow(page, "Birthday wishes").getByRole("gridcell");
  await expect(cells.first()).toBeVisible();
  const widthOf = async (column: number) => (await cells.nth(column).boundingBox())?.width ?? 0;
  expect(await widthOf(1)).toBeGreaterThanOrEqual(await widthOf(2));
});

test("a combo can be switched off at the smallest size", async ({ page }) => {
  // Application bug: the same columns do not fit at all, so the last ones are cut off.
  test.fail();
  await page.setViewportSize(SMALLEST_SIZE);
  await page.goto("/");
  const row = comboRow(page, "Birthday wishes");
  await expect(row).toBeVisible();
  await expect(enabledBox(row)).toBeInViewport({ ratio: 1 });
});

test.describe("the menu for variables", () => {
  const openMenu = async (page: Page) => {
    await page.goto("/");
    await page.getByRole("button", { name: "New Combo" }).click();
    await page.getByRole("button", { name: "Insert Variable" }).click();
    return page.getByRole("menu", { name: "Insert Variable" });
  };

  test("fits into the window", async ({ page }) => {
    // Application bug: InsertVariableMenu.tsx limits the menu to 500 px and not to the
    // space that there is, so it sticks out at the top. `#{date}` cannot be clicked.
    test.fail();
    await page.setViewportSize(DEFAULT_SIZE);
    await expect(await openMenu(page)).toBeInViewport({ ratio: 1 });
  });

  test("is dark in the dark theme", async ({ page, backend }) => {
    // Application bug: InsertVariableMenu.tsx has no classes for the dark theme.
    test.fail();
    backend.preferences.theme = "dark";
    await expect(await openMenu(page)).toHaveCSS("background-color", GRAY_800);
  });
});
