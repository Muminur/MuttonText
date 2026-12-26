import React from "react";
import { PlusIcon } from "lucide-react";
import { GroupList } from "./GroupList";
import { GroupEditor } from "./GroupEditor";
import { Group, CreateGroupInput } from "@/lib/types";
import { useGroupStore } from "@/stores/groupStore";
import { useComboStore } from "@/stores/comboStore";
import { startAction } from "@/lib/errors";
import { EVENTS } from "@/lib/events";
import { ConfirmDialog } from "../common/ConfirmDialog";

function describeDeletion(group: Group, comboCount: number, defaultName: string): string {
  const question = `Delete the group “${group.name}”?`;
  if (comboCount === 0) return `${question} It has no combos.`;
  const [combos, move, are] =
    comboCount === 1 ? ["combo", "moves", "is"] : [`${comboCount} combos`, "move", "are"];
  const switchedOff = group.enabled
    ? ""
    : ` and ${are} switched off, because this group is disabled`;
  return `${question} Its ${combos} ${move} to the group “${defaultName}”${switchedOff}.`;
}

/**
 * Sidebar component containing the group list and "Add Group" button.
 * Fixed width, scrollable if content overflows. It has no props, so that resizing
 * it does not render the list again for every movement of the mouse.
 */
export const Sidebar: React.FC = React.memo(function Sidebar() {
  const {
    groups,
    error,
    selectedGroupId,
    selectGroup,
    createGroup,
    updateGroup,
    deleteGroup,
    toggleGroup,
    reorderGroups,
    loadGroups,
  } = useGroupStore();
  // Not the whole store: selecting a combo has nothing to do with the groups.
  const combos = useComboStore((state) => state.combos);
  const loadCombos = useComboStore((state) => state.loadCombos);
  const comboCounts = React.useMemo(() => {
    const counts = new Map<string, number>();
    for (const { groupId } of combos) counts.set(groupId, (counts.get(groupId) ?? 0) + 1);
    return counts;
  }, [combos]);
  const [deletingGroup, setDeletingGroup] = React.useState<Group | undefined>(undefined);
  const [editorOpen, setEditorOpen] = React.useState(false);
  const [editingGroup, setEditingGroup] = React.useState<Group | undefined>(undefined);

  // Load groups and combos on mount
  React.useEffect(() => {
    loadGroups();
    loadCombos();
  }, [loadGroups, loadCombos]);

  // Listen for menu-triggered new-group event
  React.useEffect(() => {
    const handler = () => {
      setEditingGroup(undefined);
      setEditorOpen(true);
    };
    window.addEventListener(EVENTS.NEW_GROUP, handler);
    return () => window.removeEventListener(EVENTS.NEW_GROUP, handler);
  }, []);

  const handleEditGroup = (group: Group) => {
    setEditingGroup(group);
    setEditorOpen(true);
  };

  // The editor closes itself, or shows the error if this fails
  const handleSaveGroup = async (data: CreateGroupInput) => {
    if (editingGroup) {
      await updateGroup(editingGroup.id, data);
    } else {
      await createGroup(data);
    }
  };

  const handleAddGroup = () => {
    setEditingGroup(undefined);
    setEditorOpen(true);
  };

  const defaultName = groups.find((group) => group.isDefault)?.name ?? "Default";

  return (
    <>
      <div
        className="flex h-full flex-col bg-gray-50 dark:bg-gray-800 text-gray-900 dark:text-gray-100"
        role="navigation"
        aria-label="Group navigation"
      >
        {/* Group list area */}
        <div className="flex-1 overflow-auto p-2" data-testid="group-list-area">
          {error && (
            <div role="alert" className="mb-2 space-y-2 break-words p-2 text-sm text-red-500">
              <p>The groups could not be loaded: {error}</p>
              <button
                onClick={loadGroups}
                className="rounded border border-gray-300 px-3 py-1 text-gray-700 hover:bg-gray-100 dark:border-gray-600 dark:text-gray-300 dark:hover:bg-gray-700"
              >
                Try again
              </button>
            </div>
          )}
          <GroupList
            groups={groups}
            selectedGroupId={selectedGroupId}
            onSelectGroup={selectGroup}
            onEditGroup={handleEditGroup}
            onDeleteGroup={setDeletingGroup}
            onToggleGroup={(groupId) => startAction(toggleGroup(groupId))}
            onReorderGroups={(reordered) => startAction(reorderGroups(reordered))}
            totalComboCount={combos.length}
            comboCounts={comboCounts}
          />
        </div>

        {/* Add Group button at bottom */}
        <div className="border-t border-gray-200 dark:border-gray-700 bg-white dark:bg-gray-800 p-2">
          <button
            className="flex w-full items-center justify-center gap-1 rounded bg-blue-500 py-2 text-sm text-white hover:bg-blue-600"
            onClick={handleAddGroup}
            data-testid="add-group-button"
          >
            <PlusIcon size={16} />
            Add Group
          </button>
        </div>
      </div>

      {/* Group Editor Dialog */}
      <GroupEditor
        open={editorOpen}
        onClose={() => {
          setEditorOpen(false);
          setEditingGroup(undefined);
        }}
        onSave={handleSaveGroup}
        group={editingGroup}
      />

      <ConfirmDialog
        open={deletingGroup !== undefined}
        title="Delete Group"
        description={
          deletingGroup
            ? describeDeletion(deletingGroup, comboCounts.get(deletingGroup.id) ?? 0, defaultName)
            : ""
        }
        confirmLabel="Delete"
        onConfirm={() => deletingGroup && startAction(deleteGroup(deletingGroup.id))}
        onClose={() => setDeletingGroup(undefined)}
      />
    </>
  );
});
