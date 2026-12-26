import React from "react";
import { SearchIcon, PlusIcon } from "lucide-react";
import { ComboEditor } from "../combo/ComboEditor";
import { useComboStore } from "@/stores/comboStore";
import type { CreateComboInput } from "@/lib/types";
import { EVENTS } from "@/lib/events";

interface ContentAreaProps {
  children: React.ReactNode;
}

/**
 * Main content area that displays combo list and toolbar.
 * Contains the search input for the list and the new combo button.
 */
export const ContentArea: React.FC<ContentAreaProps> = ({ children }) => {
  const [comboEditorOpen, setComboEditorOpen] = React.useState(false);
  const createCombo = useComboStore((state) => state.createCombo);
  const searchQuery = useComboStore((state) => state.searchQuery);
  const setSearchQuery = useComboStore((state) => state.setSearchQuery);

  React.useEffect(() => {
    const handler = () => setComboEditorOpen(true);
    window.addEventListener(EVENTS.NEW_COMBO, handler);
    return () => window.removeEventListener(EVENTS.NEW_COMBO, handler);
  }, []);

  // The editor shows the error if this fails
  const handleCreateCombo = async (data: CreateComboInput) => {
    await createCombo(data);
    setComboEditorOpen(false);
  };

  const handleNewComboClick = () => {
    setComboEditorOpen(true);
  };

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      {/* Toolbar */}
      <div className="flex items-center gap-2 border-b border-gray-200 dark:border-gray-700 bg-white dark:bg-gray-800 p-2">
        {/* Search input */}
        <div className="relative flex-1">
          <SearchIcon
            size={16}
            className="absolute left-2 top-1/2 -translate-y-1/2 text-gray-400"
          />
          <input
            type="search"
            aria-label="Search combos"
            placeholder="Search combos..."
            value={searchQuery}
            onChange={(e) => setSearchQuery(e.target.value)}
            className="w-full rounded border border-gray-300 dark:border-gray-600 bg-white dark:bg-gray-700 text-gray-900 dark:text-gray-100 py-1 pl-8 pr-3 text-sm outline-none focus:border-blue-500 focus:ring-1 focus:ring-blue-500"
            data-testid="search-input"
          />
        </div>

        {/* New combo button */}
        <button
          className="flex items-center gap-1 rounded bg-blue-500 px-3 py-1 text-sm text-white hover:bg-blue-600"
          onClick={handleNewComboClick}
          data-testid="new-combo-button"
        >
          <PlusIcon size={16} />
          New Combo
        </button>
      </div>

      {/* Content */}
      <div className="flex-1 overflow-auto p-4">{children}</div>

      {/* Combo Editor Dialog */}
      <ComboEditor
        open={comboEditorOpen}
        onSave={handleCreateCombo}
        onCancel={() => setComboEditorOpen(false)}
      />
    </div>
  );
};
