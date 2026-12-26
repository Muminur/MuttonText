import { useCallback, useLayoutEffect, useRef } from "react";

/** What to go back to; for a menu item that is what the menu was opened for. */
function getOpener(): HTMLElement | null {
  const focused = document.activeElement;
  const menu = focused?.closest('[role="menu"]');
  const opener = menu
    ? document.getElementById(menu.getAttribute("aria-labelledby") ?? "")
    : focused;
  return opener instanceof HTMLElement ? opener : null;
}

/**
 * Gives the focus back when a dialog closes. Radix only does that for a dialog with
 * a `Dialog.Trigger`, and those that are opened by a menu or an event have none.
 *
 * @returns the handler for `onCloseAutoFocus`
 */
export function useReturnFocus(open: boolean) {
  const opener = useRef<HTMLElement | null>(null);

  // A layout effect comes before the dialog takes the focus.
  useLayoutEffect(() => {
    if (open) opener.current = getOpener();
  }, [open]);

  return useCallback((event: Event) => {
    event.preventDefault();
    opener.current?.focus();
  }, []);
}
