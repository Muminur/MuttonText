import type { Page } from "@playwright/test";

/** React also reports some mistakes as plain warnings. */
const REACT_WARNING =
  /^Warning: |unique "key" prop|not wrapped in act|does not recognize the|Unknown (prop|event handler)/;

/**
 * Collects everything that went wrong in the page without the test noticing: errors in
 * the console, exceptions that nothing caught, and requests that failed or went to
 * another host. The app works offline, so there should be none.
 */
export class PageLog {
  /** Warnings that do not fail the test; they are attached to the report */
  readonly warnings: string[] = [];
  private problems: string[] = [];
  private readonly expected: RegExp[] = [];

  constructor(page: Page, appOrigin: string) {
    page.on("console", (message) => {
      const text = message.text();
      if (message.type() === "error" || (message.type() === "warning" && REACT_WARNING.test(text)))
        this.add(`console.${message.type()}: ${text}`);
      else if (message.type() === "warning") this.warnings.push(text);
    });
    page.on("pageerror", (error) => this.add(`uncaught: ${error.stack ?? error}`));
    page.on("request", (request) => {
      const url = request.url();
      if (/^https?:/.test(url) && !url.startsWith(`${appOrigin}/`)) {
        this.add(`request to another host: ${url}`);
      }
    });
    page.on("requestfailed", (request) =>
      this.add(`request failed: ${request.url()} (${request.failure()?.errorText})`),
    );
    page.on("response", (response) => {
      if (response.status() >= 400) this.add(`HTTP ${response.status()}: ${response.url()}`);
    });
  }

  /** The allowlist: call this before something that the test provokes on purpose. */
  expect(problem: RegExp): void {
    this.expected.push(problem);
  }

  /** Returns and forgets the problems that were not expected. */
  takeProblems(): string[] {
    const problems = this.problems;
    this.problems = [];
    return problems;
  }

  private add(problem: string): void {
    if (!this.expected.some((pattern) => pattern.test(problem))) this.problems.push(problem);
  }
}
