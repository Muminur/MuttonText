// Radix marks the item under the mouse or the keyboard with `data-highlighted`.
const MENU_ITEM_BASE =
  "flex cursor-pointer items-center gap-2 rounded px-3 py-2 text-sm outline-none data-[disabled]:pointer-events-none data-[disabled]:opacity-50";

export const MENU_ITEM = `${MENU_ITEM_BASE} data-[highlighted]:bg-gray-100 dark:text-gray-100 dark:data-[highlighted]:bg-gray-700`;

export const MENU_ITEM_DANGER = `${MENU_ITEM_BASE} text-red-600 data-[highlighted]:bg-red-100 dark:text-red-400 dark:data-[highlighted]:bg-red-900/30`;

export const MENU_CONTENT =
  "z-50 min-w-[180px] rounded border border-gray-200 bg-white p-1 shadow-md dark:border-gray-600 dark:bg-gray-800";

export const MENU_SEPARATOR = "my-1 h-px bg-gray-200 dark:bg-gray-600";
