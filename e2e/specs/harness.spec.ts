// The other tests rely on being failed by these guards, so check that they work.
import { expect, test } from "../support/test";

const invoke = (name: string, args: object) =>
  `window.__TAURI_INTERNALS__.invoke("${name}", ${JSON.stringify(args)}).catch(() => {})`;

test("a call that the real backend would not understand is a mistake", async ({
  page,
  backend,
}) => {
  await page.goto("/");
  await page.evaluate(invoke("plugin:event|listen", { event: "x" }));
  await page.evaluate(invoke("toggle_combo", {}));
  await page.evaluate(invoke("delete_combo", { id: 1 }));
  await page.evaluate(invoke("get_all_groups", { filter: "x" }));
  expect(backend.takeMistakes()).toEqual([
    "plugin:event|listen is not a command of the fake backend",
    'toggle_combo needs "id" to be string',
    'delete_combo needs "id" to be string',
    'get_all_groups has no argument "filter"',
  ]);
});

test("errors in the page and failed requests are problems", async ({ page, pageLog }) => {
  await page.route("https://example.com/**", (route) => route.abort());
  await page.goto("/");
  await page.evaluate(() => {
    console.error("from the console");
    console.warn("Warning: from React");
    console.warn("only a warning");
    setTimeout(() => {
      throw new Error("from a timer");
    });
    fetch("/missing.json", { method: "POST" });
    fetch("https://example.com/").catch(() => {});
  });

  const problems: string[] = [];
  const all = [
    "console.error: from the console",
    "console.warning: Warning: from React",
    "uncaught: Error: from a timer",
    "HTTP 404: http://localhost:1420/missing.json",
    "request to another host: https://example.com/",
    "request failed: https://example.com/ (net::ERR_FAILED)",
  ];
  await expect(() => {
    problems.push(...pageLog.takeProblems());
    for (const problem of all) expect(problems.join("\n")).toContain(problem);
  }).toPass();
  expect(pageLog.warnings).toEqual(["only a warning"]);
  // The browser also logs the failed requests itself, perhaps a moment later.
  pageLog.expect(/Failed to load resource/);
});
