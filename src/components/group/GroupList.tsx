import React from "react";
import {
  DndContext,
  closestCenter,
  KeyboardSensor,
  PointerSensor,
  useSensor,
  useSensors,
  Announcements,
  DragEndEvent,
  UniqueIdentifier,
} from "@dnd-kit/core";
import {
  arrayMove,
  SortableContext,
  sortableKeyboardCoordinates,
  verticalListSortingStrategy,
} from "@dnd-kit/sortable";
import { GroupItem, groupLabel } from "./GroupItem";
import { useRowFocus } from "@/hooks/useRowFocus";
import { Group } from "@/lib/types";

/** Stands for the row "All Combos", which is no group */
const ALL_COMBOS = "all";

interface GroupListProps {
  groups: Group[];
  selectedGroupId: string | null;
  onSelectGroup: (groupId: string | null) => void;
  onEditGroup: (group: Group) => void;
  onDeleteGroup: (group: Group) => void;
  onToggleGroup: (groupId: string) => void;
  onReorderGroups: (groups: Group[]) => void;
  totalComboCount: number;
  comboCounts: Map<string, number>;
}

/**
 * Renders list of groups with "All Combos" virtual group at top.
 * Each group shows name and combo count.
 * Supports drag-and-drop reordering of groups.
 */
export const GroupList: React.FC<GroupListProps> = ({
  groups,
  selectedGroupId,
  onSelectGroup,
  onEditGroup,
  onDeleteGroup,
  onToggleGroup,
  onReorderGroups,
  totalComboCount,
  comboCounts,
}) => {
  const rowIds = React.useMemo(() => [ALL_COMBOS, ...groups.map((group) => group.id)], [groups]);
  const { getRowProps } = useRowFocus(rowIds);
  const selectAllCombos = () => onSelectGroup(null);

  const sensors = useSensors(
    useSensor(PointerSensor),
    useSensor(KeyboardSensor, {
      coordinateGetter: sortableKeyboardCoordinates,
    }),
  );

  const handleDragEnd = (event: DragEndEvent) => {
    const { active, over } = event;

    if (over && active.id !== over.id) {
      const oldIndex = groups.findIndex((group) => group.id === active.id);
      const newIndex = groups.findIndex((group) => group.id === over.id);

      const reorderedGroups = arrayMove(groups, oldIndex, newIndex);
      onReorderGroups(reorderedGroups);
    }
  };

  // Without this, a screen reader reads the ID of the group.
  const nameOf = (id: UniqueIdentifier) => groups.find((group) => group.id === id)?.name;
  const positionOf = (id: UniqueIdentifier) =>
    `position ${groups.findIndex((group) => group.id === id) + 1} of ${groups.length}`;
  const announcements: Announcements = {
    onDragStart: ({ active }) => `Picked up ${nameOf(active.id)}, ${positionOf(active.id)}.`,
    onDragOver: ({ active, over }) =>
      over ? `${nameOf(active.id)} is at ${positionOf(over.id)}.` : undefined,
    onDragEnd: ({ active, over }) =>
      `${nameOf(active.id)} was put at ${positionOf((over ?? active).id)}.`,
    onDragCancel: ({ active }) => `${nameOf(active.id)} stays at ${positionOf(active.id)}.`,
  };

  return (
    <DndContext
      sensors={sensors}
      collisionDetection={closestCenter}
      onDragEnd={handleDragEnd}
      accessibility={{ announcements }}
    >
      <div className="space-y-1" data-testid="group-list" role="grid" aria-label="Groups">
        {/* "All Combos" virtual group - not draggable */}
        <div
          {...getRowProps(ALL_COMBOS, { onEnter: selectAllCombos, onSpace: selectAllCombos })}
          className={`cursor-pointer rounded px-3 py-2 ${
            selectedGroupId === null
              ? "bg-blue-500 text-white"
              : "hover:bg-gray-200 dark:hover:bg-gray-700"
          }`}
          onClick={selectAllCombos}
          data-testid="all-combos-group"
          role="row"
          aria-selected={selectedGroupId === null}
          aria-label={groupLabel("All Combos", totalComboCount)}
        >
          <div role="gridcell" className="flex items-center justify-between">
            <span className="text-sm font-medium">All Combos</span>
            <span
              className={`rounded-full px-2 py-0.5 text-xs ${
                selectedGroupId === null
                  ? "bg-blue-600 text-white"
                  : "bg-gray-200 dark:bg-gray-600 text-gray-700 dark:text-gray-300"
              }`}
            >
              {totalComboCount}
            </span>
          </div>
        </div>

        {/* Regular groups - draggable */}
        <SortableContext
          items={groups.map((group) => group.id)}
          strategy={verticalListSortingStrategy}
        >
          {groups.map((group) => {
            const isSelected = selectedGroupId === group.id;
            return (
              <GroupItem
                key={group.id}
                group={group}
                comboCount={comboCounts.get(group.id) ?? 0}
                isSelected={isSelected}
                rowProps={getRowProps(group.id, {
                  onEnter: () => onEditGroup(group),
                  onSpace: () => onSelectGroup(isSelected ? null : group.id),
                  onDelete: group.isDefault ? undefined : () => onDeleteGroup(group),
                })}
                onSelect={() => onSelectGroup(group.id)}
                onEdit={() => onEditGroup(group)}
                onDelete={() => onDeleteGroup(group)}
                onToggle={() => onToggleGroup(group.id)}
              />
            );
          })}
        </SortableContext>
      </div>
    </DndContext>
  );
};
