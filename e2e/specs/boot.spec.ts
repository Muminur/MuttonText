import {
  chooseFromMenuBar,
  comboGrid,
  comboRow,
  enabledBox,
  groupGrid,
  groupRow,
} from "../support/app";
import { expect, test } from "../support/test";

test("shows the menu, the groups and the combos of the backend", async ({ page, backend }) => {
  await page.goto("/");

  await expect(page).toHaveTitle("MuttonText");
  const menu = page.getByRole("navigation", { name: "Main menu" });
  await expect(menu.getByRole("button")).toHaveText(["File", "Combos", "Groups", "Help"]);

  const groups = page.getByRole("navigation", { name: "Group navigation" }).getByRole("row");
  await expect(groups).toHaveCount(5);
  for (const [i, name] of [
    "All Combos, 11 combos",
    "Default, 2 combos",
    "Work, 4 combos",
    "Personal, 3 combos",
    "Code, 2 combos",
  ].entries()) {
    await expect(groups.nth(i)).toHaveAccessibleName(name);
  }
  await expect(groupRow(page, "All Combos")).toHaveAttribute("aria-selected", "true");

  await expect(comboGrid(page)).toHaveAttribute("aria-rowcount", "12"); // and the header
  for (const { name, enabled } of backend.combos) {
    await expect(comboRow(page, name)).toBeVisible();
    await expect(enabledBox(comboRow(page, name))).toBeChecked({ checked: enabled });
  }
  const signature = comboRow(page, "Email signature");
  await expect(signature.getByRole("gridcell").nth(1)).toHaveText(
    "Email signatureFull signature for new mails",
  );
  await expect(signature.getByRole("gridcell").nth(2)).toHaveText("mysig");
  await expect(signature.getByRole("gridcell").nth(4)).toHaveText("Work");
  await expect(signature.getByRole("gridcell").nth(5)).toHaveText("12/22/2026");
});

test("starts with an empty library", async ({ page, backend }) => {
  backend.combos = [];
  await page.goto("/");

  await expect(page.getByText("No combos found")).toBeVisible();
  await expect(groupRow(page, "All Combos")).toHaveAccessibleName("All Combos, 0 combos");
  await expect(page.getByRole("button", { name: "New Combo" })).toBeEnabled();
});

test("renders only the visible part of a long list", async ({ page, backend }) => {
  const [first] = backend.combos;
  backend.combos = Array.from({ length: 1000 }, (_, i) => {
    const number = String(i).padStart(3, "0");
    const id = first.id.slice(0, -3) + number;
    return { ...first, id, name: `Combo ${number}`, keyword: `combo${number}` };
  });
  await page.goto("/");

  await expect(comboRow(page, "Combo 000")).toBeVisible();
  await expect(comboGrid(page)).toHaveAttribute("aria-rowcount", "1001");
  expect(await comboGrid(page).getByRole("row").count()).toBeLessThan(50);
});

test("searches the list and filters it by group", async ({ page }) => {
  await page.goto("/");
  const rows = comboGrid(page).getByRole("rowgroup").getByRole("row");
  await expect(rows).toHaveCount(11);

  const search = page.getByRole("searchbox", { name: "Search combos" });
  await search.fill("springfield");
  await expect(rows).toHaveCount(1);
  await expect(comboRow(page, "Home address")).toBeVisible();
  await search.fill("nothing like this");
  await expect(page.getByText("No combos found matching your search")).toBeVisible();
  await search.clear();
  await expect(rows).toHaveCount(11);

  await groupRow(page, "Personal").click();
  await expect(rows).toHaveCount(3);
  await expect(groupGrid(page).getByRole("row", { selected: true })).toHaveCount(1);
  await groupRow(page, "All Combos").click();
  await expect(rows).toHaveCount(11);
});

test("shows the version of the backend", async ({ page, backend }) => {
  await page.goto("/");
  await chooseFromMenuBar(page, "Help", "About");
  const about = page.getByRole("dialog", { name: "MuttonText" });
  await expect(about.getByText(`Version: ${backend.version}`)).toBeVisible();
});

test("shows the same library after a reload", async ({ page }) => {
  await page.goto("/");
  await enabledBox(comboRow(page, "Email signature")).click();
  await expect(enabledBox(comboRow(page, "Email signature"))).not.toBeChecked();

  await page.reload();
  await expect(enabledBox(comboRow(page, "Email signature"))).not.toBeChecked();
});
