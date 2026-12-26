import { describe, it, expect, vi } from "vitest";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { InsertVariableMenu } from "../InsertVariableMenu";

// The Rust test `test_all_variables_in_the_menu_are_evaluated` reads the menu
// and checks that the engine evaluates every variable in it.
describe("InsertVariableMenu", () => {
  async function openMenu() {
    const user = userEvent.setup();
    const onInsert = vi.fn();
    render(<InsertVariableMenu onInsert={onInsert} />);
    await user.click(screen.getByRole("button", { name: "Insert Variable" }));
    return { user, onInsert, items: await screen.findAllByRole("menuitem") };
  }

  it("offers only the variables that the engine evaluates", async () => {
    const { items } = await openMenu();
    const names = items.map((item) => /#\{(\w+)/.exec(item.textContent ?? "")?.[1]);
    expect(new Set(names)).toEqual(
      new Set([
        "date",
        "time",
        "dateTime",
        "clipboard",
        "combo",
        "lower",
        "upper",
        "cursor",
        "envVar",
      ]),
    );
  });

  it("inserts date formats that work without being edited", async () => {
    const { user, onInsert } = await openMenu();
    await user.click(screen.getByRole("menuitem", { name: /tomorrow/i }));
    await waitFor(() => expect(onInsert).toHaveBeenCalledWith("#{dateTime:+1d:%Y-%m-%d}"));
    expect(onInsert).toHaveBeenCalledTimes(1);
  });

  it("gives the focus back to its button if nothing was chosen", async () => {
    const { user, onInsert } = await openMenu();
    await user.keyboard("{Escape}");
    await waitFor(() => expect(screen.getByRole("button")).toHaveFocus());
    expect(onInsert).not.toHaveBeenCalled();
  });

  it("does not promise a date in the format of the locale", async () => {
    await openMenu();
    expect(screen.queryByText(/locale/i)).not.toBeInTheDocument();
  });
});
