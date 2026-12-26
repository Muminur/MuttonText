import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { invoke } from "@tauri-apps/api/core";
import { StartupWarnings } from "../StartupWarnings";

describe("StartupWarnings", () => {
  beforeEach(() => {
    vi.mocked(invoke).mockReset();
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it("follows the problems that the engine has at the moment", async () => {
    vi.useFakeTimers();
    let warnings = ["Library restored"];
    vi.mocked(invoke).mockImplementation(async () => warnings);
    const shown = () => screen.queryAllByRole("listitem").map((item) => item.textContent);
    const poll = () => act(() => vi.advanceTimersByTimeAsync(5000));
    const { unmount } = render(<StartupWarnings />);
    await act(() => vi.advanceTimersByTimeAsync(0));
    expect(shown()).toEqual(["Library restored"]);

    fireEvent.click(screen.getByRole("button", { name: "Dismiss" }));
    await poll();
    expect(shown()).toEqual([]);

    // The keyboard listener failed a while after the start.
    warnings = ["Library restored", "No display"];
    await poll();
    expect(shown()).toEqual(["No display"]);
    warnings = ["Library restored"];
    await poll();
    expect(shown()).toEqual([]);

    // The same problem occurs again after it was dismissed and solved.
    for (let i = 0; i < 2; i++) {
      warnings = ["Library restored", "No display"];
      await poll();
      expect(shown()).toEqual(["No display"]);
      fireEvent.click(screen.getByRole("button", { name: "Dismiss" }));
      await poll();
      expect(shown()).toEqual([]);
      warnings = ["Library restored"];
      await poll();
    }

    const calls = vi.mocked(invoke).mock.calls.length;
    unmount();
    await vi.advanceTimersByTimeAsync(60000);
    expect(invoke).toHaveBeenCalledTimes(calls);
  });

  it("asks again only after the last answer", async () => {
    vi.useFakeTimers();
    const answers: ((warnings: string[]) => void)[] = [];
    vi.mocked(invoke).mockImplementation(() => new Promise((resolve) => answers.push(resolve)));
    render(<StartupWarnings />);
    await act(() => vi.advanceTimersByTimeAsync(60000));
    expect(invoke).toHaveBeenCalledTimes(1);

    answers[0](["No display"]);
    await act(() => vi.advanceTimersByTimeAsync(4999));
    expect(screen.getByText("No display")).toBeInTheDocument();
    expect(invoke).toHaveBeenCalledTimes(1);
    await act(() => vi.advanceTimersByTimeAsync(1));
    expect(invoke).toHaveBeenCalledTimes(2);
  });

  it("goes on after an error", async () => {
    vi.useFakeTimers();
    const log = vi.spyOn(console, "error").mockImplementation(() => {});
    vi.mocked(invoke).mockRejectedValueOnce(new Error("busy")).mockResolvedValue(["No display"]);
    render(<StartupWarnings />);
    await act(() => vi.advanceTimersByTimeAsync(5000));
    expect(screen.getByText("No display")).toBeInTheDocument();
    expect(log).toHaveBeenCalledTimes(1);
    log.mockRestore();
  });

  it("shows every warning until it is dismissed", async () => {
    vi.mocked(invoke).mockResolvedValue(["Library restored", "Preferences reset"]);
    render(<StartupWarnings />);

    expect(await screen.findByText("Library restored")).toBeInTheDocument();
    expect(screen.getByText("Preferences reset")).toBeInTheDocument();
    expect(screen.getByRole("alert")).toBeInTheDocument();
    expect(invoke).toHaveBeenCalledWith("get_startup_warnings");

    await userEvent.click(screen.getByRole("button", { name: "Dismiss" }));
    expect(screen.queryByText("Library restored")).not.toBeInTheDocument();
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  it("shows nothing without warnings or without the backend", async () => {
    vi.mocked(invoke).mockResolvedValue([]);
    const { container, unmount } = render(<StartupWarnings />);
    await waitFor(() => expect(invoke).toHaveBeenCalled());
    expect(container).toBeEmptyDOMElement();
    unmount();

    const log = vi.spyOn(console, "error").mockImplementation(() => {});
    vi.mocked(invoke).mockRejectedValue(new Error("no backend"));
    const { container: second } = render(<StartupWarnings />);
    await waitFor(() => expect(log).toHaveBeenCalled());
    expect(second).toBeEmptyDOMElement();
    log.mockRestore();
  });
});
