// How the app hears about something that it did not ask for. It subscribes to no Tauri
// events (a call of `listen` would fail every test, see fakeBackend.ts); it polls the
// startup warnings and the accessibility permission. Its own DOM events connect the menu
// bar with the editors.
import type { Page } from "@playwright/test";
import { chooseFromMenuBar, comboRow } from "../support/app";
import { expect, test } from "../support/test";

const RECOVERED =
  "The combo library could not be read (Serialization error: expected value at line 1 column 1). " +
  "The unreadable file was kept as /home/alex/.config/muttontext/combos.json.corrupt. " +
  "The newest backup, from 2026-12-20 09:15 with 11 combo(s), was restored.";
const NO_KEYBOARD = "the keyboard cannot be read";

/** Both intervals are shorter. */
const POLL_INTERVAL_MS = 5000;

/** Runs a check that needs the next poll, without waiting for it in real time. */
const afterNextPoll = (page: Page, check: () => Promise<void>) =>
  expect(async () => {
    await page.clock.fastForward(POLL_INTERVAL_MS);
    await check();
  }).toPass();

const warnings = (page: Page) => page.getByRole("alert").getByRole("listitem");

test.beforeEach(({ page }) => page.clock.install());

test("a recovery at the start is reported until it is dismissed", async ({ page, backend }) => {
  backend.startupWarnings = [RECOVERED];
  await page.goto("/");
  await expect(warnings(page)).toHaveText([RECOVERED]);
  await expect(comboRow(page, "Email signature")).toBeVisible();

  await page.getByRole("button", { name: "Dismiss" }).click();
  await expect(page.getByRole("alert")).toBeHidden();
  const polls = () => backend.callsOf("get_startup_warnings").length;
  const before = polls();
  await afterNextPoll(page, async () => expect(polls()).toBeGreaterThan(before));
  await expect(page.getByRole("alert")).toBeHidden();
});

test("an engine that fails later is reported, and again after a recovery", async ({
  page,
  backend,
}) => {
  const running = backend.engine;
  const failed = { ...running, status: "failed", isRunning: false, reason: NO_KEYBOARD } as const;
  const message = `Text expansion does not work: ${NO_KEYBOARD}.`;
  await page.goto("/");
  await expect(comboRow(page, "Email signature")).toBeVisible();
  await expect(page.getByRole("alert")).toBeHidden();

  backend.engine = failed;
  await afterNextPoll(page, () => expect(warnings(page)).toHaveText([message], { timeout: 500 }));
  await page.getByRole("button", { name: "Dismiss" }).click();
  await expect(page.getByRole("alert")).toBeHidden();

  backend.engine = running;
  const polls = () => backend.callsOf("get_startup_warnings").length;
  const before = polls();
  await afterNextPoll(page, async () => expect(polls()).toBeGreaterThan(before));
  backend.engine = failed;
  await afterNextPoll(page, () => expect(warnings(page)).toHaveText([message], { timeout: 500 }));

  // It also goes away by itself.
  backend.engine = running;
  await afterNextPoll(page, () => expect(page.getByRole("alert")).toBeHidden({ timeout: 500 }));
});

test("a new warning does not bring back a dismissed one", async ({ page, backend }) => {
  backend.startupWarnings = [RECOVERED];
  await page.goto("/");
  await page.getByRole("button", { name: "Dismiss" }).click();
  await expect(page.getByRole("alert")).toBeHidden();

  backend.engine = { ...backend.engine, status: "failed", reason: NO_KEYBOARD };
  await afterNextPoll(page, () =>
    expect(warnings(page)).toHaveText([/^Text expansion does not work/], { timeout: 500 }),
  );
});

test("the polling goes on after an error", async ({ page, backend, pageLog }) => {
  pageLog.expect(/^console\.error: Failed to get the startup warnings:/);
  backend.fail("get_startup_warnings", { code: "ENGINE_ERROR", message: "The engine is busy" });
  await page.goto("/");
  await expect(comboRow(page, "Email signature")).toBeVisible();
  await expect.poll(() => backend.callsOf("get_startup_warnings").length).toBeGreaterThan(0);

  backend.recover("get_startup_warnings");
  backend.startupWarnings = [RECOVERED];
  await afterNextPoll(page, () => expect(warnings(page)).toHaveText([RECOVERED], { timeout: 500 }));
});

test("the accessibility permission is requested until it is granted", async ({ page, backend }) => {
  backend.accessibilityGranted = false;
  await page.goto("/");
  await expect(page.getByText("Accessibility permission required.")).toBeVisible();
  await page.getByRole("button", { name: "Open Settings" }).click();
  await expect.poll(() => backend.callsOf("request_accessibility")).toEqual([{}]);

  backend.accessibilityGranted = true;
  await afterNextPoll(page, () =>
    expect(page.getByText("Accessibility permission required.")).toBeHidden({ timeout: 500 }),
  );
});

for (const [menu, item, dialog] of [
  ["File", "New Combo", "Create Combo"],
  ["File", "New Group", "New Group"],
  ["Groups", "New Group", "New Group"],
]) {
  test(`${menu} > ${item} opens the editor`, async ({ page }) => {
    await page.goto("/");
    await chooseFromMenuBar(page, menu, item);
    await expect(page.getByRole("dialog", { name: dialog })).toBeVisible();
  });
}
