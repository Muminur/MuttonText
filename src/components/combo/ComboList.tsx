// ComboList - Displays combos in a virtualized grid view with sorting and filtering
import { useState, useMemo, useCallback, useRef } from "react";
import { defaultRangeExtractor, useVirtualizer } from "@tanstack/react-virtual";
import type { Range } from "@tanstack/react-virtual";
import { ChevronUp, ChevronDown } from "lucide-react";
import { useComboStore } from "../../stores/comboStore";
import { useGroupStore } from "../../stores/groupStore";
import { useDebouncedValue } from "../../hooks/useDebouncedValue";
import { useRowFocus } from "../../hooks/useRowFocus";
import { startAction } from "../../lib/errors";
import { ConfirmDialog } from "../common/ConfirmDialog";
import { COLUMNS, ComboItem } from "./ComboItem";
import { ComboEditor } from "./ComboEditor";
import type { Combo, CreateComboInput, UpdateComboInput } from "../../lib/types";

type SortField = "name" | "keyword" | "lastUsed" | "useCount";
type SortDirection = "asc" | "desc";

const SEARCH_DELAY_MS = 300;

interface SortableHeaderProps {
  column: (typeof COLUMNS)[keyof typeof COLUMNS];
  label: string;
  /** Undefined unless the list is sorted by this column */
  direction?: SortDirection;
  onSort: () => void;
}

function SortableHeader({ column, label, direction, onSort }: SortableHeaderProps) {
  const Indicator = direction === "asc" ? ChevronUp : ChevronDown;
  return (
    <div
      {...column}
      role="columnheader"
      aria-sort={direction && (direction === "asc" ? "ascending" : "descending")}
    >
      <button onClick={onSort} className="text-left font-medium hover:text-blue-600">
        {label}
        {direction && <Indicator className="inline w-4 h-4 ml-1" aria-hidden="true" />}
      </button>
    </div>
  );
}

export function ComboList() {
  const {
    combos,
    loading,
    error,
    loadCombos,
    actionError,
    setActionError,
    searchQuery,
    selectedIds,
    selectCombo,
    selectAll,
    updateCombo,
    deleteCombo,
  } = useComboStore();
  const selectedGroupId = useGroupStore((state) => state.selectedGroupId);

  // The search box is in the toolbar, see ContentArea
  const debouncedQuery = useDebouncedValue(searchQuery, SEARCH_DELAY_MS);
  const [sortField, setSortField] = useState<SortField>("name");
  const [sortDirection, setSortDirection] = useState<SortDirection>("asc");
  const [editingCombo, setEditingCombo] = useState<Combo | undefined>(undefined);
  const [editorOpen, setEditorOpen] = useState(false);
  const [deletingCombo, setDeletingCombo] = useState<Combo | undefined>(undefined);

  const parentRef = useRef<HTMLDivElement>(null);

  // Filter and sort combos
  const filteredAndSortedCombos = useMemo(() => {
    // First, filter by selected group
    let result = selectedGroupId
      ? combos.filter((combo) => combo.groupId === selectedGroupId)
      : [...combos];

    // Filter by search query
    if (debouncedQuery.trim()) {
      const query = debouncedQuery.toLowerCase();
      result = result.filter(
        (combo) =>
          combo.name.toLowerCase().includes(query) ||
          combo.keyword.toLowerCase().includes(query) ||
          combo.description.toLowerCase().includes(query) ||
          combo.snippet.toLowerCase().includes(query),
      );
    }

    // Sort
    result.sort((a, b) => {
      let aValue: string | number = "";
      let bValue: string | number = "";

      switch (sortField) {
        case "name":
          aValue = a.name.toLowerCase();
          bValue = b.name.toLowerCase();
          break;
        case "keyword":
          aValue = a.keyword.toLowerCase();
          bValue = b.keyword.toLowerCase();
          break;
        case "lastUsed":
          aValue = a.lastUsed ? new Date(a.lastUsed).getTime() : 0;
          bValue = b.lastUsed ? new Date(b.lastUsed).getTime() : 0;
          break;
        case "useCount":
          aValue = a.useCount;
          bValue = b.useCount;
          break;
      }

      if (aValue < bValue) return sortDirection === "asc" ? -1 : 1;
      if (aValue > bValue) return sortDirection === "asc" ? 1 : -1;
      return 0;
    });

    return result;
  }, [combos, selectedGroupId, debouncedQuery, sortField, sortDirection]);

  const visibleIds = useMemo(
    () => filteredAndSortedCombos.map((c) => c.id),
    [filteredAndSortedCombos],
  );

  const scrollToIndex = useRef((_index: number) => {});
  const { activeIndex, getRowProps } = useRowFocus(
    visibleIds,
    useCallback((index: number) => scrollToIndex.current(index), []),
  );

  // Virtualizer for performance
  const rowVirtualizer = useVirtualizer({
    count: visibleIds.length,
    getScrollElement: () => parentRef.current,
    estimateSize: () => 56,
    getItemKey: useCallback((index: number) => visibleIds[index], [visibleIds]),
    // The row that is in the tab order has to exist, wherever the list is scrolled to.
    rangeExtractor: useCallback(
      (range: Range) =>
        [...new Set([activeIndex, ...defaultRangeExtractor(range)])].sort((a, b) => a - b),
      [activeIndex],
    ),
    overscan: 5,
  });
  scrollToIndex.current = (index) => rowVirtualizer.scrollToIndex(index);

  // Handle column header click for sorting
  const handleSort = (field: SortField) => {
    if (sortField === field) {
      // Toggle direction
      setSortDirection(sortDirection === "asc" ? "desc" : "asc");
    } else {
      // New field, default to ascending
      setSortField(field);
      setSortDirection("asc");
    }
  };

  const sortableHeader = (label: string, field: Exclude<SortField, "useCount">) => (
    <SortableHeader
      column={COLUMNS[field]}
      label={label}
      direction={sortField === field ? sortDirection : undefined}
      onSort={() => handleSort(field)}
    />
  );

  // Check if all visible combos are selected
  const allSelected = visibleIds.length > 0 && visibleIds.every((id) => selectedIds.has(id));
  const someSelected = visibleIds.some((id) => selectedIds.has(id)) && !allSelected;

  // Select or deselect the visible combos. The others stay as they are.
  const handleSelectAll = () => {
    const ids = new Set(selectedIds);
    visibleIds.forEach((id) => (allSelected ? ids.delete(id) : ids.add(id)));
    selectAll([...ids]);
  };

  // Handle edit combo
  const handleEditCombo = (combo: Combo) => {
    setEditingCombo(combo);
    setEditorOpen(true);
  };

  // Handle save edited combo; the editor shows the error if this fails
  const handleSaveCombo = async (data: CreateComboInput | UpdateComboInput) => {
    if (editingCombo) {
      await updateCombo(editingCombo.id, data as UpdateComboInput);
    }
    setEditorOpen(false);
    setEditingCombo(undefined);
  };

  if (loading) {
    return (
      <div className="flex items-center justify-center h-full">
        <div className="text-gray-500">Loading combos...</div>
      </div>
    );
  }

  if (error) {
    return (
      <div className="flex items-center justify-center h-full">
        <div role="alert" className="space-y-3 text-center">
          <div className="text-red-500">
            <div className="font-semibold">Error loading combos</div>
            <div className="text-sm">{error}</div>
          </div>
          <button
            onClick={loadCombos}
            className="rounded border border-gray-300 dark:border-gray-600 px-3 py-1.5 text-sm text-gray-600 dark:text-gray-400 hover:bg-gray-50 dark:hover:bg-gray-700"
          >
            Try again
          </button>
        </div>
      </div>
    );
  }

  return (
    <div className="flex flex-col h-full">
      {actionError && (
        <div
          role="alert"
          className="flex items-center justify-between px-4 py-2 text-sm text-red-500 border-b border-gray-200 dark:border-gray-700"
        >
          <span className="max-h-24 min-w-0 overflow-y-auto break-words">{actionError}</span>
          <button
            onClick={() => setActionError(null)}
            className="ml-3 px-2 py-1 rounded hover:bg-gray-100 dark:hover:bg-gray-700"
          >
            Dismiss
          </button>
        </div>
      )}

      {/* Virtualized list */}
      <div className="flex-1 overflow-hidden flex flex-col">
        {filteredAndSortedCombos.length === 0 ? (
          <div className="flex items-center justify-center h-full">
            <div className="text-gray-500">
              {debouncedQuery ? "No combos found matching your search" : "No combos found"}
            </div>
          </div>
        ) : (
          <div
            role="grid"
            aria-label="Combos"
            aria-multiselectable="true"
            aria-rowcount={visibleIds.length + 1}
            aria-colcount={Object.keys(COLUMNS).length}
            className="combo-list flex min-h-0 flex-1 flex-col"
          >
            {/* Leaves room for a scrollbar like the body, so that the columns line up */}
            <div
              role="row"
              aria-rowindex={1}
              className="combo-columns overflow-hidden [scrollbar-gutter:stable] bg-gray-50 dark:bg-gray-800 border-b border-gray-200 dark:border-gray-700 px-4 py-3"
            >
              <div
                {...COLUMNS.select}
                role="columnheader"
                className="flex items-center justify-center"
              >
                <input
                  type="checkbox"
                  checked={allSelected}
                  ref={(input) => {
                    if (input) {
                      input.indeterminate = someSelected;
                    }
                  }}
                  onChange={handleSelectAll}
                  className="w-4 h-4 cursor-pointer"
                  aria-label={allSelected ? "Deselect all" : "Select all"}
                  title={allSelected ? "Deselect all" : "Select all"}
                />
              </div>
              {sortableHeader("Name", "name")}
              {sortableHeader("Keyword", "keyword")}
              <div {...COLUMNS.snippet} role="columnheader">
                <span className="font-medium">Snippet</span>
              </div>
              <div {...COLUMNS.group} role="columnheader">
                <span className="font-medium">Group</span>
              </div>
              {sortableHeader("Last Used", "lastUsed")}
              <div {...COLUMNS.enabled} role="columnheader" className="text-center font-medium">
                Enabled
              </div>
            </div>

            {/* Virtualized body */}
            <div
              ref={parentRef}
              role="rowgroup"
              tabIndex={-1}
              className="flex-1 overflow-y-auto overflow-x-hidden [scrollbar-gutter:stable]"
            >
              <div
                role="presentation"
                style={{
                  height: `${rowVirtualizer.getTotalSize()}px`,
                  width: "100%",
                  position: "relative",
                }}
              >
                {rowVirtualizer.getVirtualItems().map((virtualRow) => {
                  const combo = filteredAndSortedCombos[virtualRow.index];
                  const toggleSelected = () => selectCombo(combo.id, { ctrl: true });
                  const handleDelete = () => setDeletingCombo(combo);
                  return (
                    <div
                      key={virtualRow.key}
                      role="presentation"
                      data-index={virtualRow.index}
                      ref={rowVirtualizer.measureElement}
                      style={{
                        position: "absolute",
                        top: 0,
                        left: 0,
                        width: "100%",
                        transform: `translateY(${virtualRow.start}px)`,
                      }}
                    >
                      <ComboItem
                        combo={combo}
                        rowIndex={virtualRow.index + 2}
                        rowProps={getRowProps(combo.id, {
                          onEnter: () => handleEditCombo(combo),
                          onSpace: toggleSelected,
                          onDelete: handleDelete,
                        })}
                        onSelect={(options) => selectCombo(combo.id, { ...options, visibleIds })}
                        onEdit={() => handleEditCombo(combo)}
                        onDelete={handleDelete}
                      />
                    </div>
                  );
                })}
              </div>
            </div>
          </div>
        )}
      </div>

      <ConfirmDialog
        open={deletingCombo !== undefined}
        title="Delete Combo"
        description={`Are you sure you want to delete “${deletingCombo?.name || deletingCombo?.keyword}”? This action cannot be undone.`}
        confirmLabel="Delete"
        onConfirm={() => deletingCombo && startAction(deleteCombo(deletingCombo.id))}
        onClose={() => setDeletingCombo(undefined)}
      />

      {/* Combo Editor Dialog */}
      <ComboEditor
        open={editorOpen}
        combo={editingCombo}
        onSave={handleSaveCombo}
        onCancel={() => {
          setEditorOpen(false);
          setEditingCombo(undefined);
        }}
      />
    </div>
  );
}
