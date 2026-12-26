import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { invoke } from "@tauri-apps/api/core";
import { getVersion } from "@tauri-apps/api/app";
import { openUrl } from "@tauri-apps/plugin-opener";
import { createDefaultPreferences } from "@/lib/utils";
import capability from "../../../../src-tauri/capabilities/default.json";
import { UpdatesTab } from "../UpdatesTab";

vi.mock("@tauri-apps/api/app", () => ({ getVersion: vi.fn() }));
vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: vi.fn() }));

const page = "https://github.com/Muminur/MuttonText/releases/tag/v9.9.9";
const release = {
  tag_name: "v9.9.9",
  name: "9.9.9",
  body: "Notes",
  published_at: "2026-01-01T00:00:00Z",
  html_url: page,
  assets: [],
};
const failure = { code: "UPDATE_ERROR", message: "not a version" };

let answer: unknown;
let commands: Record<string, () => unknown>;
const click = (name: string) => userEvent.click(screen.getByRole("button", { name }));

async function check() {
  render(<UpdatesTab preferences={createDefaultPreferences()} onChange={vi.fn()} />);
  await screen.findByText("Current version: 1.0.0");
  await click("Check for Updates");
}

describe("UpdatesTab", () => {
  beforeEach(() => {
    commands = { check_for_updates: () => "available", skip_update_version: () => null };
    vi.mocked(invoke).mockReset();
    vi.mocked(invoke).mockImplementation(async (command) => commands[command]());
    vi.mocked(getVersion).mockResolvedValue("1.0.0");
    vi.mocked(openUrl).mockReset().mockResolvedValue(undefined);
    answer = release;
    vi.stubGlobal("fetch", async () => ({ ok: true, json: async () => answer }));
  });
  afterEach(() => vi.unstubAllGlobals());

  it("shows the message of a backend error", async () => {
    commands.check_for_updates = () => Promise.reject(failure);
    await check();
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Update check failed: not a version",
    );
  });

  it("says that the version is the latest one", async () => {
    commands.check_for_updates = () => "latest";
    await check();
    expect(await screen.findByRole("status")).toHaveTextContent(
      "You are running the latest version.",
    );
  });

  it("skips a version, but still shows it to whoever asks for it", async () => {
    await check();
    await screen.findByText("Version 9.9.9 is available");
    commands.skip_update_version = () => Promise.reject(failure);
    await click("Skip This Version");
    expect(await screen.findByRole("alert")).toHaveTextContent("not a version");
    expect(screen.getByText("Version 9.9.9 is available")).toBeInTheDocument();

    commands.skip_update_version = () => null;
    await click("Skip This Version");
    expect(invoke).toHaveBeenLastCalledWith("skip_update_version", { version: "9.9.9" });
    expect(await screen.findByRole("status")).toHaveTextContent("You skipped version 9.9.9.");
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    expect(screen.queryByText("Version 9.9.9 is available")).not.toBeInTheDocument();

    // Also after a restart, when only the backend knows about it.
    commands.check_for_updates = () => "skipped";
    await click("Check for Updates");
    expect(await screen.findByRole("status")).toHaveTextContent("You skipped version 9.9.9.");
    await click("Show it anyway");
    expect(screen.getByText("Version 9.9.9 is available")).toBeInTheDocument();
  });

  it.each([
    "http://github.com/Muminur/MuttonText",
    "https://example.org/github.com",
    "https://github.com.example.org/",
    "https://github.com@example.org/",
    "https://github.com:8443/",
    "file:///C:/Windows/System32/calc.exe",
    "calc.exe",
  ])("does not open %s, which is not on GitHub", async (url) => {
    const asset = (name: string) => ({ name, browser_download_url: url });
    const assets = [".exe", ".dmg", ".AppImage"].map(asset);
    answer = { ...release, html_url: url, assets };
    await check();
    await screen.findByText("Version 9.9.9 is available");
    for (const name of ["Download Update", "View Release Notes"]) {
      await click(name);
      expect(await screen.findByRole("alert")).toHaveTextContent("could not be opened");
    }
    expect(openUrl).not.toHaveBeenCalled();
  });

  // Tauri refuses every address that does not match, see `contract_tests.rs`.
  it("opens the page and the file of a release, which the capability allows", async () => {
    const folder = "https://github.com/Muminur/MuttonText/releases/";
    const scopes = capability.permissions.flatMap((p) => (typeof p === "string" ? [] : p.allow));
    expect(scopes).toEqual([{ url: `${folder}*` }]);

    const file = `${folder}download/v9.9.9/MuttonText`;
    const asset = (end: string) => ({ name: end, browser_download_url: `${file}${end}` });
    answer = { ...release, assets: [".exe", ".dmg", ".AppImage"].map(asset) };
    await check();
    await screen.findByText("Version 9.9.9 is available");
    await click("Download Update");
    await click("View Release Notes");
    const opened = vi.mocked(openUrl).mock.calls.map(([url]) => String(url));
    expect(opened).toEqual([expect.stringContaining(file), page]);
    expect(opened.every((url) => url.startsWith(folder))).toBe(true);
  });

  it("opens an address in the way in which the browser reads it", async () => {
    // Tauri would compare it with the capability as it is written here.
    answer = { ...release, html_url: `${page}/../../../../other/repository` };
    await check();
    await screen.findByText("Version 9.9.9 is available");
    await click("View Release Notes");
    expect(openUrl).toHaveBeenCalledWith("https://github.com/Muminur/other/repository");
  });

  it("shortens long release notes and shows them as text", async () => {
    answer = { ...release, body: `<img src=x onerror=alert(1)>${"x".repeat(100_000)}` };
    await check();
    const notes = await screen.findByText(/^<img src=x/);
    expect(notes.textContent!.length).toBeLessThan(3_000);
    expect(notes.querySelector("img")).toBeNull();
    const [, sent] = vi.mocked(invoke).mock.lastCall!;
    expect(JSON.stringify(sent).length).toBeLessThan(4_000);
  });

  it.each([[null], [{}], [{ ...release, tag_name: 9 }], [{ ...release, assets: "none" }]])(
    "says that an answer is not a release (%#)",
    async (unexpected) => {
      answer = unexpected;
      await check();
      expect(await screen.findByRole("alert")).toHaveTextContent(
        "Update check failed: GitHub sent an unexpected answer",
      );
      expect(invoke).not.toHaveBeenCalled();
    },
  );

  it("accepts a release without notes", async () => {
    answer = { ...release, body: null };
    await check();
    expect(await screen.findByText("Version 9.9.9 is available")).toBeInTheDocument();
  });

  it("says why a page could not be opened", async () => {
    await check();
    await screen.findByText("Version 9.9.9 is available");
    await click("Download Update");
    expect(openUrl).toHaveBeenCalledWith(page);
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();

    vi.mocked(openUrl).mockRejectedValue("no browser");
    await click("View Release Notes");
    expect(await screen.findByRole("alert")).toHaveTextContent("no browser");
  });
});
