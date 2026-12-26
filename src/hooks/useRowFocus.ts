import { useCallback, useEffect, useRef, useState } from "react";
import type { FocusEventHandler, KeyboardEvent, RefCallback } from "react";

/** What the keys do that are pressed on a row */
interface RowActions {
  onEnter: () => void;
  onSpace: () => void;
  onDelete?: () => void;
}

export interface RowProps {
  ref?: RefCallback<HTMLElement>;
  tabIndex?: number;
  onFocus?: FocusEventHandler<HTMLElement>;
  onKeyDown?: (event: KeyboardEvent<HTMLElement>) => void;
}

/** Opens the context menu of a row like a right click on it. */
function openContextMenu(row: HTMLElement) {
  const { left, bottom } = row.getBoundingClientRect();
  row.dispatchEvent(
    new MouseEvent("contextmenu", {
      bubbles: true,
      cancelable: true,
      clientX: left + 16,
      clientY: bottom,
    }),
  );
}

/**
 * Keyboard operation of a list of rows: only one row is in the tab order, and the
 * arrow keys, Home and End move the focus to another one.
 *
 * @param ids - the rows in the order in which they are shown; has to be memoized
 * @param scrollToIndex - makes a list that does not render all rows show this one
 */
export function useRowFocus(ids: string[], scrollToIndex?: (index: number) => void) {
  const [activeId, setActiveId] = useState<string | null>(null);
  const rows = useRef(new Map<string, HTMLElement>());
  const focusWhenShown = useRef<string | null>(null);
  const foundIndex = activeId === null ? 0 : ids.indexOf(activeId);
  const activeIndex = Math.max(foundIndex, 0);

  const focusRow = useCallback(
    (index: number) => {
      const id = ids[index];
      if (id === undefined) return;
      setActiveId(id);
      const row = rows.current.get(id);
      if (row) {
        focusWhenShown.current = null;
        row.focus();
      } else {
        focusWhenShown.current = id;
        scrollToIndex?.(index);
      }
    },
    [ids, scrollToIndex],
  );

  // Without this, the focus is lost when the row that has it is deleted.
  const lastIndex = useRef(0);
  useEffect(() => {
    if (foundIndex >= 0) {
      lastIndex.current = foundIndex;
    } else if (document.activeElement === document.body) {
      focusRow(Math.min(lastIndex.current, ids.length - 1));
    } else {
      setActiveId(null);
    }
  }, [foundIndex, focusRow, ids]);

  const getRowProps = (id: string, { onEnter, onSpace, onDelete }: RowActions): RowProps => ({
    ref: (row) => {
      if (!row) {
        rows.current.delete(id);
        return;
      }
      rows.current.set(id, row);
      if (focusWhenShown.current === id) {
        focusWhenShown.current = null;
        row.focus();
      }
    },
    tabIndex: ids[activeIndex] === id ? 0 : -1,
    onFocus: () => setActiveId(id),
    onKeyDown: (event) => {
      // Not the keys for a control inside of the row, and no shortcuts
      if (event.target !== event.currentTarget) return;
      if (event.ctrlKey || event.metaKey || event.altKey) return;
      const index = ids.indexOf(id);
      switch (event.key) {
        case "ArrowDown":
          focusRow(index + 1);
          break;
        case "ArrowUp":
          focusRow(index - 1);
          break;
        case "Home":
          focusRow(0);
          break;
        case "End":
          focusRow(ids.length - 1);
          break;
        case "Enter":
          onEnter();
          break;
        case " ":
          onSpace();
          break;
        case "Delete":
        case "Backspace": // the delete key of a Mac
          onDelete?.();
          break;
        case "ContextMenu":
          openContextMenu(event.currentTarget);
          break;
        case "F10":
          if (!event.shiftKey) return;
          openContextMenu(event.currentTarget);
          break;
        default:
          return;
      }
      event.preventDefault();
    },
  });

  return { activeIndex, getRowProps };
}
