import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { invoke } from "@tauri-apps/api/core";
import { StartupWarnings } from "../StartupWarnings";

describe("StartupWarnings", () => {
  beforeEach(() => {
    vi.mocked(invoke).mockReset();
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
