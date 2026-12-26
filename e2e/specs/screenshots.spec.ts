// Makes the pictures for the README: npm run test:e2e:screenshots. The tag keeps these out
// of the normal run. Look at the pictures before you commit them.
import type { Page } from "@playwright/test";
import { chooseFromMenuBar, comboRow } from "../support/app";
import { expect, test } from "../support/test";

const save = (page: Page, name: string) =>
  page.screenshot({ path: `docs/assets/screenshots/${name}.png`, animations: "disabled" });

test.describe("screenshots", { tag: "@screenshots" }, () => {
  test("main window", async ({ page }) => {
    await page.goto("/");
    await expect(comboRow(page, "Today's date")).toBeVisible();
    await save(page, "main-window");
  });

  test("main window, dark", async ({ page, backend }) => {
    backend.preferences.theme = "dark";
    await page.goto("/");
    await expect(page.locator("html")).toHaveClass("dark");
    await expect(comboRow(page, "Today's date")).toBeVisible();
    await save(page, "main-window-dark");
  });

  test("combo editor with the menu for variables", async ({ page }) => {
    await page.goto("/");
    await comboRow(page, "Meeting notes").dblclick();
    const editor = page.getByRole("dialog", { name: "Edit Combo" });
    // Scrolled down, there is room for the menu below its button.
    await editor.getByRole("checkbox", { name: "Enabled" }).scrollIntoViewIfNeeded();
    await editor.getByRole("button", { name: "Insert Variable" }).click();
    const menu = page.getByRole("menu", { name: "Insert Variable" });
    await expect(menu).toBeInViewport({ ratio: 1 });
    await menu.getByRole("menuitem", { name: "#{dateTime} " }).hover();
    await save(page, "combo-editor");
  });

  test("preferences", async ({ page, backend }) => {
    backend.preferences.excludedApps = ["keepassxc", "gnome-terminal"];
    await page.goto("/");
    await chooseFromMenuBar(page, "File", "Preferences");
    const dialog = page.getByRole("dialog", { name: "Preferences" });
    await dialog.getByRole("tab", { name: "Advanced" }).click();
    await expect(dialog.getByRole("listitem")).toHaveCount(2);
    await save(page, "preferences");
  });

  test("backups", async ({ page, backend }) => {
    const { combos, groups, preferences } = backend;
    backend.backups = [
      { timestamp: "2026-12-22T15:05:12Z", sizeBytes: 9_412, count: 11 },
      { timestamp: "2026-12-21T09:02:40Z", sizeBytes: 9_388, count: 11 },
      { timestamp: "2026-12-18T16:41:03Z", sizeBytes: 8_870, count: 10 },
      { timestamp: "2026-12-12T19:26:55Z", sizeBytes: 7_951, count: 9 },
    ].map(({ timestamp, sizeBytes, count }) => ({
      id: timestamp,
      timestamp,
      sizeBytes,
      combos: combos.slice(0, count),
      groups,
      preferences,
    }));
    await page.goto("/");
    await chooseFromMenuBar(page, "File", "Backups...");
    const dialog = page.getByRole("dialog", { name: "Backup Manager" });
    await expect(dialog.getByRole("button", { name: /^Restore the backup of / })).toHaveCount(4);
    await dialog.getByText("The oldest backups are removed").click(); // hides the focus ring
    await save(page, "backups");
  });
});
