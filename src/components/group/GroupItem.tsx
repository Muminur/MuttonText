import React from "react";
import * as ContextMenu from "@radix-ui/react-context-menu";
import { useSortable } from "@dnd-kit/sortable";
import { CSS } from "@dnd-kit/utilities";
import { GripVertical } from "lucide-react";
import { Group } from "@/lib/types";
import type { RowProps } from "@/hooks/useRowFocus";
import { MENU_CONTENT, MENU_ITEM, MENU_ITEM_DANGER, MENU_SEPARATOR } from "../common/menuStyles";

interface GroupItemProps {
  group: Group;
  comboCount: number;
  isSelected: boolean;
  rowProps: RowProps;
  onSelect: () => void;
  onEdit: () => void;
  onDelete: () => void;
  onToggle: () => void;
}

/** What a screen reader says for a row */
export function groupLabel(name: string, comboCount: number, enabled = true): string {
  const count = comboCount === 1 ? "1 combo" : `${comboCount} combos`;
  return `${name}, ${count}${enabled ? "" : ", disabled"}`;
}

/**
 * Individual group item with name, combo count badge, and context menu.
 * Highlighted when selected, double-click or Enter to edit.
 * Supports drag-and-drop reordering with drag handle.
 */
export const GroupItem: React.FC<GroupItemProps> = ({
  group,
  comboCount,
  isSelected,
  rowProps,
  onSelect,
  onEdit,
  onDelete,
  onToggle,
}) => {
  const { attributes, listeners, setNodeRef, transform, transition, isDragging } = useSortable({
    id: group.id,
  });

  const rowId = `group-row-${group.id}`;
  const style = {
    transform: CSS.Transform.toString(transform),
    transition,
  };

  return (
    <div
      ref={setNodeRef}
      style={style}
      className={isDragging ? "opacity-50" : ""}
      role="presentation"
    >
      <ContextMenu.Root>
        <ContextMenu.Trigger asChild>
          <div
            {...rowProps}
            id={rowId}
            role="row"
            aria-selected={isSelected}
            aria-label={groupLabel(group.name, comboCount, group.enabled)}
            className={`cursor-pointer rounded px-3 py-2 ${
              isSelected ? "bg-blue-500 text-white" : "hover:bg-gray-200 dark:hover:bg-gray-700"
            } ${!group.enabled ? "opacity-50" : ""}`}
            onClick={onSelect}
            onDoubleClick={onEdit}
            data-testid={`group-item-${group.id}`}
          >
            <div role="gridcell">
              <div className="flex items-center justify-between">
                <div className="flex min-w-0 items-center gap-2">
                  {/* Drag handle */}
                  <button
                    className={`cursor-grab active:cursor-grabbing ${
                      isSelected ? "text-white" : "text-gray-400"
                    } hover:text-gray-600`}
                    {...attributes}
                    {...listeners}
                    tabIndex={rowProps.tabIndex}
                    aria-label={`Move ${group.name}`}
                    data-testid={`group-drag-handle-${group.id}`}
                  >
                    <GripVertical size={16} />
                  </button>
                  <span className="min-w-0 break-words text-sm font-medium">{group.name}</span>
                </div>
                <span
                  className={`rounded-full px-2 py-0.5 text-xs ${
                    isSelected
                      ? "bg-blue-600 text-white"
                      : "bg-gray-200 dark:bg-gray-600 text-gray-700 dark:text-gray-300"
                  }`}
                >
                  {comboCount}
                </span>
              </div>
              {group.description && (
                <p
                  className={`mt-1 truncate text-xs ${
                    isSelected ? "text-blue-100" : "text-gray-500 dark:text-gray-400"
                  } ml-6`}
                >
                  {group.description}
                </p>
              )}
            </div>
          </div>
        </ContextMenu.Trigger>

        <ContextMenu.Portal>
          <ContextMenu.Content
            className={MENU_CONTENT}
            aria-labelledby={rowId}
            data-testid="group-context-menu"
          >
            <ContextMenu.Item className={MENU_ITEM} onSelect={onEdit}>
              Edit
            </ContextMenu.Item>
            <ContextMenu.Item className={MENU_ITEM} onSelect={onToggle}>
              {group.enabled ? "Disable" : "Enable"}
            </ContextMenu.Item>
            <ContextMenu.Separator className={MENU_SEPARATOR} />
            <ContextMenu.Item
              className={MENU_ITEM_DANGER}
              disabled={group.isDefault}
              onSelect={onDelete}
            >
              Delete
            </ContextMenu.Item>
          </ContextMenu.Content>
        </ContextMenu.Portal>
      </ContextMenu.Root>
    </div>
  );
};
