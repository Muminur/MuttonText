import { describe, it, expect, vi, beforeEach } from "vitest";
import { act, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { invoke } from "@tauri-apps/api/core";
import { ComboEditor } from "../ComboEditor";
import { useGroupStore } from "../../../stores/groupStore";
import { usePreferencesStore } from "../../../stores/preferencesStore";
import { createDefaultPreferences } from "../../../lib/utils";
import type { Combo } from "../../../lib/types";

const group = {
  id: "3f2b8c1e-9d4a-4f6b-8a2e-1c5d7e9f0a1b",
  name: "General",
  description: "",
  enabled: true,
  isDefault: true,
  createdAt: "2026-01-01T00:00:00Z",
  modifiedAt: "2026-01-01T00:00:00Z",
};

// Covers the glue between react-hook-form, @hookform/resolvers and zod.
describe("ComboEditor validation", () => {
  beforeEach(() => {
    useGroupStore.setState({ groups: [group], selectedGroupId: null });
    usePreferencesStore.setState({ preferences: null });
    vi.mocked(invoke).mockReset();
    vi.mocked(invoke).mockResolvedValue(null);
  });

  it("warns about a keyword that cannot be triggered, but saves it", async () => {
    vi.mocked(invoke).mockImplementation(async (_command, args) =>
      (args as { keyword: string }).keyword.startsWith(";") ? "Will not expand" : null,
    );
    const user = userEvent.setup();
    const onSave = vi.fn();
    render(<ComboEditor open onSave={onSave} onCancel={vi.fn()} />);
    const keyword = screen.getByLabelText("Keyword *");

    await user.type(keyword, ";sig");
    expect(await screen.findByText("Will not expand")).toBeInTheDocument();
    expect(invoke).toHaveBeenLastCalledWith("get_keyword_warning", { keyword: ";sig" });

    await user.type(screen.getByLabelText("Snippet *"), "Best regards");
    await user.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(onSave).toHaveBeenCalledTimes(1));

    await user.clear(keyword);
    await user.type(keyword, "sig");
    await waitFor(() => expect(screen.queryByText("Will not expand")).not.toBeInTheDocument());
  });

  it("shows why saving failed and keeps the input", async () => {
    const user = userEvent.setup();
    const failure = { code: "VALIDATION_ERROR", message: "Keyword 'sig' is already used" };
    const onSave = vi.fn().mockRejectedValueOnce(failure).mockResolvedValueOnce(undefined);
    render(<ComboEditor open onSave={onSave} onCancel={vi.fn()} />);

    await user.type(screen.getByLabelText("Keyword *"), "sig");
    await user.type(screen.getByLabelText("Snippet *"), "Best regards");
    await user.click(screen.getByRole("button", { name: "Save" }));

    expect(await screen.findByRole("alert")).toHaveTextContent(failure.message);
    expect(screen.getByLabelText("Snippet *")).toHaveValue("Best regards");
    await user.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(screen.queryByRole("alert")).not.toBeInTheDocument());
  });

  // The end of saving would close whatever editor has been opened in the meantime.
  it("stays open until saving has ended", async () => {
    const user = userEvent.setup();
    let fail: (reason: unknown) => void;
    const onSave = () => new Promise<void>((_, reject) => (fail = reject));
    const onCancel = vi.fn();
    render(<ComboEditor open onSave={onSave} onCancel={onCancel} />);
    await user.type(screen.getByLabelText("Keyword *"), "sig");
    await user.type(screen.getByLabelText("Snippet *"), "Best regards");
    await user.click(screen.getByRole("button", { name: "Save" }));

    await waitFor(() => expect(screen.getByRole("button", { name: "Cancel" })).toBeDisabled());
    await user.click(screen.getByRole("button", { name: "Close" }));
    await user.keyboard("{Escape}");
    expect(onCancel).not.toHaveBeenCalled();

    await act(async () => fail({ code: "STORAGE_ERROR", message: "disk full" }));
    await user.keyboard("{Escape}");
    expect(onCancel).toHaveBeenCalledTimes(1);
  });

  it("ties the messages to their fields", async () => {
    render(<ComboEditor open onSave={vi.fn()} onCancel={vi.fn()} />);
    const fields = ["Keyword *", "Snippet *"].map((label) => screen.getByLabelText(label));
    for (const field of fields) expect(field).not.toBeInvalid();
    await userEvent.type(fields[0], "a b");
    await userEvent.click(screen.getByRole("button", { name: "Save" }));

    await waitFor(() => expect(fields[0]).toBeInvalid());
    expect(fields[0]).toHaveAccessibleDescription("Keyword cannot contain spaces");
    expect(fields[1]).toBeInvalid();
    expect(fields[1]).toHaveAccessibleDescription("Snippet cannot be empty");
    expect(screen.getByLabelText("Name")).not.toBeInvalid();
  });

  it("puts new combos into the default group and trims the keyword", async () => {
    const other = { ...group, id: "3f2b8c1e-9d4a-4f6b-8a2e-1c5d7e9f0a1c", isDefault: false };
    useGroupStore.setState({ groups: [other, group] });
    const user = userEvent.setup();
    const onSave = vi.fn();
    render(<ComboEditor open onSave={onSave} onCancel={vi.fn()} />);

    await user.type(screen.getByLabelText("Keyword *"), " sig ");
    await user.type(screen.getByLabelText("Snippet *"), "Best regards");
    await user.click(screen.getByRole("button", { name: "Save" }));

    await waitFor(() => expect(onSave).toHaveBeenCalledTimes(1));
    expect(onSave.mock.calls[0][0]).toMatchObject({ keyword: "sig", groupId: group.id });
  });

  it("shows schema error messages and does not save invalid input", async () => {
    const user = userEvent.setup();
    const onSave = vi.fn();
    render(<ComboEditor open onSave={onSave} onCancel={vi.fn()} />);

    await user.type(screen.getByLabelText("Keyword *"), "s");
    await user.click(screen.getByRole("button", { name: "Save" }));

    expect(await screen.findByText("Keyword must be at least 2 characters")).toBeInTheDocument();
    expect(screen.getByText("Snippet cannot be empty")).toBeInTheDocument();
    expect(onSave).not.toHaveBeenCalled();
  });

  it("saves valid input", async () => {
    const user = userEvent.setup();
    const onSave = vi.fn();
    render(<ComboEditor open onSave={onSave} onCancel={vi.fn()} />);

    await user.type(screen.getByLabelText("Keyword *"), "sig");
    await user.type(screen.getByLabelText("Snippet *"), "Best regards");
    await user.click(screen.getByRole("button", { name: "Save" }));

    await waitFor(() => expect(onSave).toHaveBeenCalledTimes(1));
    expect(onSave.mock.calls[0][0]).toMatchObject({
      keyword: "sig",
      snippet: "Best regards",
      groupId: group.id,
    });
  });

  const other = {
    ...group,
    id: "3f2b8c1e-9d4a-4f6b-8a2e-1c5d7e9f0a1c",
    name: "Work",
    isDefault: false,
  };
  const groupField = () => screen.getByRole("combobox", { name: "Group" });

  it("keeps the input when the groups change", async () => {
    const user = userEvent.setup();
    useGroupStore.setState({ groups: [] });
    const onSave = vi.fn();
    render(<ComboEditor open onSave={onSave} onCancel={vi.fn()} />);
    await user.type(screen.getByLabelText("Keyword *"), "sig");
    await user.type(screen.getByLabelText("Snippet *"), "Best regards");

    // The groups are loaded, and the default one becomes another one.
    act(() => useGroupStore.setState({ groups: [group] }));
    expect(screen.getByLabelText("Keyword *")).toHaveValue("sig");
    expect(groupField()).toHaveTextContent("General");
    act(() => useGroupStore.setState({ groups: [other] }));
    expect(screen.getByLabelText("Snippet *")).toHaveValue("Best regards");
    expect(groupField()).toHaveTextContent("Work");

    await user.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(onSave).toHaveBeenCalledTimes(1));
    expect(onSave.mock.calls[0][0]).toMatchObject({ keyword: "sig", groupId: other.id });
  });

  it("says that a group is missing, and which text is too long", async () => {
    const user = userEvent.setup();
    useGroupStore.setState({ groups: [] });
    const combo = { id: "c", name: "", description: "d".repeat(10_001), keyword: "sig" } as Combo;
    const onSave = vi.fn();
    render(
      <ComboEditor
        open
        combo={{ ...combo, snippet: "text", groupId: "", matchingMode: "strict" }}
        onSave={onSave}
        onCancel={vi.fn()}
      />,
    );
    await user.click(screen.getByRole("button", { name: "Save" }));
    expect(await screen.findByText("Choose a group")).toBeInTheDocument();
    expect(screen.getByText(/^Description .*10,?000/)).toBeInTheDocument();
    expect(onSave).not.toHaveBeenCalled();
  });

  it("takes the defaults for a new combo from the preferences and the sidebar", async () => {
    const user = userEvent.setup();
    useGroupStore.setState({ groups: [group, other], selectedGroupId: other.id });
    usePreferencesStore.setState({
      preferences: {
        ...createDefaultPreferences(),
        defaultMatchingMode: "loose",
        defaultCaseSensitive: true,
      },
    });
    const onSave = vi.fn();
    render(<ComboEditor open onSave={onSave} onCancel={vi.fn()} />);
    expect(groupField()).toHaveTextContent("Work");
    expect(screen.getByRole("radio", { name: /Loose/ })).toBeChecked();
    expect(screen.getByRole("checkbox", { name: "Case Sensitive" })).toBeChecked();

    await user.type(screen.getByLabelText("Keyword *"), "sig");
    await user.type(screen.getByLabelText("Snippet *"), "Best regards");
    await user.click(screen.getByRole("checkbox", { name: "Enabled" }));
    await user.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(onSave).toHaveBeenCalledTimes(1));
    expect(onSave.mock.calls[0][0]).toMatchObject({
      groupId: other.id,
      matchingMode: "loose",
      caseSensitive: true,
      enabled: false,
    });
  });

  it.each(["mouse", "keyboard"])(
    "goes on typing behind a variable that was chosen with the %s",
    async (device) => {
      const user = userEvent.setup();
      render(<ComboEditor open onSave={vi.fn()} onCancel={vi.fn()} />);
      const snippet = screen.getByLabelText<HTMLTextAreaElement>("Snippet *");
      await user.type(snippet, "Dear NAME,");
      snippet.setSelectionRange(5, 9); // is replaced

      const button = screen.getByRole("button", { name: "Insert Variable" });
      act(() => button.focus());
      if (device === "mouse") {
        await user.click(button);
        await user.click(await screen.findByRole("menuitem", { name: /^#\{clipboard\}/ }));
      } else {
        await user.keyboard("{Enter}");
        await screen.findByRole("menu");
        await user.keyboard("#{{clip{Enter}");
      }
      await waitFor(() => expect(snippet).toHaveFocus());
      expect(snippet).toHaveValue("Dear #{clipboard},");
      expect([snippet.selectionStart, snippet.selectionEnd]).toEqual([17, 17]);
      await user.keyboard("!");
      expect(snippet).toHaveValue("Dear #{clipboard}!,");
    },
  );

  it("drops the message about the snippet as soon as there is one", async () => {
    const user = userEvent.setup();
    render(<ComboEditor open onSave={vi.fn()} onCancel={vi.fn()} />);
    await user.click(screen.getByRole("button", { name: "Save" }));
    expect(await screen.findByText("Snippet cannot be empty")).toBeInTheDocument();
    await user.type(screen.getByLabelText("Snippet *"), "x");
    await waitFor(() =>
      expect(screen.queryByText("Snippet cannot be empty")).not.toBeInTheDocument(),
    );
  });
});
