import { defineConfig, devices } from "@playwright/test";

// @ts-expect-error process is a nodejs global
const isCI = Boolean(process.env.CI);

const baseURL = "http://localhost:1420";

// The tests run the real frontend in a browser. The Rust side is replaced, see
// e2e/support/fakeBackend.ts, because Playwright cannot drive a Tauri window.
export default defineConfig({
  testDir: "./e2e/specs",
  fullyParallel: true,
  forbidOnly: isCI,
  retries: isCI ? 1 : 0,
  reporter: [["list"], ["html", { open: "never" }]],
  use: {
    ...devices["Desktop Chrome"],
    baseURL,
    viewport: { width: 1280, height: 800 },
    // The app shows dates in the format of the system.
    locale: "en-US",
    timezoneId: "UTC",
    trace: "on-first-retry",
  },
  projects: [
    { name: "chromium", grepInvert: /@screenshots/ },
    // Writes the pictures for the README into docs/assets/screenshots.
    { name: "screenshots", grep: /@screenshots/ },
  ],
  webServer: {
    command: "npm run dev",
    url: baseURL,
    // Locally, this tests whatever app already runs on this port.
    reuseExistingServer: !isCI,
    timeout: 120_000,
  },
});
