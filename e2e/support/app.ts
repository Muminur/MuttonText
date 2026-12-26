// How the tests find the parts of the app, always by role and name like a screen reader
import type { FileChooser, Locator, Page } from "@playwright/test";

export const comboGrid = (page: Page) => page.getByRole("grid", { name: "Combos" });
export const groupGrid = (page: Page) => page.getByRole("grid", { name: "Groups" });

/** The label of a row goes on after the name, so "Work" does not find "Workshop". */
export const comboRow = (page: Page, name: string) =>
  comboGrid(page).getByRole("row", { name: `${name}, keyword: ` });
export const groupRow = (page: Page, name: string) =>
  groupGrid(page).getByRole("row", { name: `${name}, ` });

export const enabledBox = (row: Locator) => row.getByRole("checkbox", { name: "Enabled" });

export async function chooseFromMenuBar(page: Page, menu: string, item: string): Promise<void> {
  await page
    .getByRole("navigation", { name: "Main menu" })
    .getByRole("button", { name: menu })
    .click();
  await page.getByRole("menuitem", { name: item }).click();
}

export async function chooseFromRowMenu(row: Locator, item: string): Promise<void> {
  await row.click({ button: "right" });
  await row.page().getByRole("menuitem", { name: item }).click();
}

/** Answers the question of a confirmation */
export async function confirm(page: Page, button: string): Promise<void> {
  await page.getByRole("alertdialog").getByRole("button", { name: button, exact: true }).click();
}

/** Chooses a file with the import dialog, which has to be open */
export async function chooseImportFile(
  page: Page,
  file: Parameters<FileChooser["setFiles"]>[0],
): Promise<void> {
  const chooser = page.waitForEvent("filechooser");
  await page.getByRole("button", { name: "Choose File" }).click();
  await (await chooser).setFiles(file);
}
