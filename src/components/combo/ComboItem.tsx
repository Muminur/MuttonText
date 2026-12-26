// ComboItem - Grid row for a single combo with context menu
import * as ContextMenu from "@radix-ui/react-context-menu";
import * as Tooltip from "@radix-ui/react-tooltip";
import { ChevronRight, Edit, Copy, FolderOpen, Trash2, Power, PowerOff } from "lucide-react";
import { useComboStore } from "../../stores/comboStore";
import { useGroupStore } from "../../stores/groupStore";
import { startAction } from "../../lib/errors";
import { MENU_CONTENT, MENU_ITEM, MENU_ITEM_DANGER, MENU_SEPARATOR } from "../common/menuStyles";
import type { RowProps } from "../../hooks/useRowFocus";
import type { Combo } from "../../lib/types";

export const COLUMNS = "40px 1fr 120px 1fr 120px 120px 80px";

interface ComboItemProps {
  combo: Combo;
  /** Position in the grid; the header is row 1 */
  rowIndex: number;
  rowProps: RowProps;
  onSelect: (options: { ctrl?: boolean; shift?: boolean }) => void;
  onEdit: () => void;
  onDelete: () => void;
}

/** Format last used date */
function formatLastUsed(lastUsed: string | null) {
  return lastUsed ? new Date(lastUsed).toLocaleDateString() : "Never";
}

/** Truncate snippet for display */
function truncateSnippet(snippet: string, maxLength = 50) {
  return snippet.length <= maxLength ? snippet : snippet.slice(0, maxLength) + "...";
}

const stopPropagation = (event: React.MouseEvent) => event.stopPropagation();

/** The groups that a combo can be moved to. Only rendered while the menu is open. */
function GroupMenuItems({ combo }: { combo: Combo }) {
  const groups = useGroupStore((state) => state.groups);
  const moveComboToGroup = useComboStore((state) => state.moveComboToGroup);

  return groups.map((group) => (
    <ContextMenu.Item
      key={group.id}
      className={MENU_ITEM}
      disabled={group.id === combo.groupId}
      onSelect={() => startAction(moveComboToGroup(combo.id, group.id))}
    >
      {group.name}
    </ContextMenu.Item>
  ));
}

export function ComboItem({
  combo,
  rowIndex,
  rowProps,
  onSelect,
  onEdit,
  onDelete,
}: ComboItemProps) {
  const isSelected = useComboStore((state) => state.selectedIds.has(combo.id));
  const duplicateCombo = useComboStore((state) => state.duplicateCombo);
  const toggleCombo = useComboStore((state) => state.toggleCombo);
  const group = useGroupStore((state) => state.groups.find((g) => g.id === combo.groupId));
  const groupDisabled = group?.enabled === false;
  const rowId = `combo-row-${combo.id}`;

  const handleToggleEnabled = () => startAction(toggleCombo(combo.id));

  // Ctrl+Click: toggle selection, Shift+Click: range selection
  const handleClick = (event: React.MouseEvent) =>
    onSelect({ ctrl: event.ctrlKey || event.metaKey, shift: event.shiftKey });

  return (
    <ContextMenu.Root>
      <ContextMenu.Trigger asChild>
        <div
          {...rowProps}
          id={rowId}
          className={`grid items-center border-b border-gray-200 dark:border-gray-700 hover:bg-gray-50 dark:hover:bg-gray-700 cursor-pointer px-4 py-2 focus-visible:-outline-offset-2 ${
            isSelected ? "bg-blue-50 dark:bg-blue-900/30" : ""
          } ${groupDisabled ? "opacity-50" : ""}`}
          title={groupDisabled ? "Inactive because its group is disabled" : undefined}
          style={{ gridTemplateColumns: COLUMNS }}
          onClick={handleClick}
          onDoubleClick={onEdit}
          role="row"
          aria-rowindex={rowIndex}
          aria-selected={isSelected}
          aria-label={`${combo.name || "Unnamed"}, keyword: ${combo.keyword}`}
        >
          <div
            role="gridcell"
            className="flex items-center justify-center py-1"
            onClick={stopPropagation}
            onDoubleClick={stopPropagation}
          >
            <input
              type="checkbox"
              checked={isSelected}
              onChange={() => onSelect({ ctrl: true })}
              tabIndex={rowProps.tabIndex}
              aria-label="Select"
              className="w-4 h-4 cursor-pointer"
            />
          </div>
          <div role="gridcell" className="min-w-0 break-words py-1">
            <div className="font-medium">{combo.name}</div>
            {combo.description && <div className="text-sm text-gray-500">{combo.description}</div>}
          </div>
          <div role="gridcell" className="min-w-0 break-words py-1">
            <code className="px-2 py-1 bg-gray-100 dark:bg-gray-700 rounded text-sm font-mono">
              {combo.keyword}
            </code>
          </div>
          <div
            role="gridcell"
            className="min-w-0 break-words text-sm text-gray-600 dark:text-gray-400 font-mono py-1"
          >
            {truncateSnippet(combo.snippet)}
          </div>
          <div role="gridcell" className="min-w-0 break-words text-sm py-1">
            {group?.name || "Unknown"}
          </div>
          <div role="gridcell" className="text-sm py-1">
            <Tooltip.Provider>
              <Tooltip.Root>
                <Tooltip.Trigger asChild>
                  <span className="cursor-help">{formatLastUsed(combo.lastUsed)}</span>
                </Tooltip.Trigger>
                <Tooltip.Portal>
                  <Tooltip.Content
                    className="bg-gray-900 text-white px-3 py-2 rounded text-sm"
                    sideOffset={5}
                  >
                    Used {combo.useCount} times
                    <Tooltip.Arrow className="fill-gray-900" />
                  </Tooltip.Content>
                </Tooltip.Portal>
              </Tooltip.Root>
            </Tooltip.Provider>
          </div>
          <div
            role="gridcell"
            className="text-center py-1"
            onClick={stopPropagation}
            onDoubleClick={stopPropagation}
          >
            <input
              type="checkbox"
              checked={combo.enabled}
              onChange={handleToggleEnabled}
              tabIndex={rowProps.tabIndex}
              aria-label="Enabled"
              className="w-4 h-4 cursor-pointer"
            />
          </div>
        </div>
      </ContextMenu.Trigger>

      <ContextMenu.Portal>
        <ContextMenu.Content className={MENU_CONTENT} aria-labelledby={rowId}>
          <ContextMenu.Item className={MENU_ITEM} onSelect={onEdit}>
            <Edit className="w-4 h-4" />
            Edit
          </ContextMenu.Item>
          <ContextMenu.Item
            className={MENU_ITEM}
            onSelect={() => startAction(duplicateCombo(combo.id))}
          >
            <Copy className="w-4 h-4" />
            Duplicate
          </ContextMenu.Item>
          <ContextMenu.Sub>
            <ContextMenu.SubTrigger className={MENU_ITEM}>
              <FolderOpen className="w-4 h-4" />
              Move to Group
              <ChevronRight className="ml-auto w-4 h-4" />
            </ContextMenu.SubTrigger>
            <ContextMenu.Portal>
              <ContextMenu.SubContent className={`${MENU_CONTENT} max-h-[60vh] overflow-y-auto`}>
                <GroupMenuItems combo={combo} />
              </ContextMenu.SubContent>
            </ContextMenu.Portal>
          </ContextMenu.Sub>
          <ContextMenu.Separator className={MENU_SEPARATOR} />
          <ContextMenu.Item className={MENU_ITEM} onSelect={handleToggleEnabled}>
            {combo.enabled ? (
              <>
                <PowerOff className="w-4 h-4" />
                Disable
              </>
            ) : (
              <>
                <Power className="w-4 h-4" />
                Enable
              </>
            )}
          </ContextMenu.Item>
          <ContextMenu.Separator className={MENU_SEPARATOR} />
          <ContextMenu.Item className={MENU_ITEM_DANGER} onSelect={onDelete}>
            <Trash2 className="w-4 h-4" />
            Delete
          </ContextMenu.Item>
        </ContextMenu.Content>
      </ContextMenu.Portal>
    </ContextMenu.Root>
  );
}
