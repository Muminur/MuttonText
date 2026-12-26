import { test as base, expect } from "@playwright/test";
import { FakeBackend } from "./fakeBackend";
import { PageLog } from "./pageLog";

interface Fixtures {
  /** What the app talks to instead of Rust; can be changed before `page.goto` */
  backend: FakeBackend;
  pageLog: PageLog;
}

/** Fails every test in which the app had a problem, whatever the test looks at itself. */
export const test = base.extend<Fixtures>({
  pageLog: [
    async ({ page, baseURL }, use, testInfo) => {
      const log = new PageLog(page, baseURL ?? "");
      await use(log);
      if (log.warnings.length > 0) {
        const body = log.warnings.join("\n\n");
        await testInfo.attach("console warnings", { body, contentType: "text/plain" });
      }
      expect(log.takeProblems(), "problems in the page").toEqual([]);
    },
    { auto: true },
  ],
  backend: [
    async ({ page }, use) => {
      const backend = new FakeBackend();
      await backend.install(page);
      await use(backend);
      expect(backend.takeMistakes(), "calls that the backend does not understand").toEqual([]);
    },
    { auto: true },
  ],
});

export { expect };
