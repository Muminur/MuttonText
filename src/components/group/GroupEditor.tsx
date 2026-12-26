import React from "react";
import * as Dialog from "@radix-ui/react-dialog";
import { X } from "lucide-react";
import { getErrorMessage } from "@/lib/errors";
import { useReturnFocus } from "@/hooks/useReturnFocus";
import { Group, CreateGroupInput } from "@/lib/types";

interface GroupEditorProps {
  open: boolean;
  onClose: () => void;
  /** If this rejects, the dialog shows the error and stays open */
  onSave: (data: CreateGroupInput) => Promise<void> | void;
  group?: Group;
}

/**
 * Dialog for creating or editing a group.
 * Name field (required), Description field (optional).
 */
export const GroupEditor: React.FC<GroupEditorProps> = ({ open, onClose, onSave, group }) => {
  const [name, setName] = React.useState(group?.name || "");
  const [description, setDescription] = React.useState(group?.description || "");
  const [errors, setErrors] = React.useState<{ name?: string }>({});
  const [saving, setSaving] = React.useState(false);
  const returnFocus = useReturnFocus(open);

  React.useEffect(() => {
    if (group) {
      setName(group.name);
      setDescription(group.description);
    } else {
      setName("");
      setDescription("");
    }
    setErrors({});
  }, [group, open]);

  const handleSave = async () => {
    // Validation
    const newErrors: { name?: string } = {};
    if (!name.trim()) {
      newErrors.name = "Name is required";
    }

    if (Object.keys(newErrors).length > 0) {
      setErrors(newErrors);
      return;
    }

    setErrors({});
    setSaving(true);
    try {
      await onSave({
        name: name.trim(),
        description: description.trim(),
        enabled: group?.enabled ?? true,
      });
      onClose();
    } catch (error) {
      setErrors({ name: getErrorMessage(error) });
    } finally {
      setSaving(false);
    }
  };

  const handleCancel = () => {
    // The end of saving would close whatever editor has been opened in the meantime.
    if (saving) return;
    setErrors({});
    onClose();
  };

  return (
    <Dialog.Root open={open} onOpenChange={(open) => !open && handleCancel()}>
      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 z-50 bg-black/50" />
        <Dialog.Content
          onCloseAutoFocus={returnFocus}
          className="fixed left-1/2 top-1/2 z-50 w-full max-w-md -translate-x-1/2 -translate-y-1/2 rounded-lg bg-white dark:bg-gray-800 p-6 shadow-lg"
          data-testid="group-editor-dialog"
        >
          <div className="mb-4 flex items-center justify-between">
            <Dialog.Title className="text-lg font-semibold text-gray-900 dark:text-gray-100">
              {group ? "Edit Group" : "New Group"}
            </Dialog.Title>
            <Dialog.Close asChild>
              <button
                className="rounded p-1 text-gray-400 dark:text-gray-500 hover:bg-gray-100 dark:hover:bg-gray-700"
                aria-label="Close"
              >
                <X size={20} />
              </button>
            </Dialog.Close>
          </div>
          <Dialog.Description className="sr-only">
            {group ? "Edit an existing group" : "Create a new group"}
          </Dialog.Description>

          <div className="space-y-4">
            {/* Name field */}
            <div>
              <label
                htmlFor="group-name"
                className="mb-1 block text-sm font-medium text-gray-700 dark:text-gray-300"
              >
                Name <span className="text-red-500">*</span>
              </label>
              <input
                id="group-name"
                type="text"
                value={name}
                onChange={(e) => setName(e.target.value)}
                className={`w-full rounded border px-3 py-2 text-sm outline-none focus:ring-2 focus:ring-blue-500 dark:bg-gray-700 dark:text-gray-100 placeholder:text-gray-400 dark:placeholder:text-gray-500 ${
                  errors.name
                    ? "border-red-500 dark:border-red-500"
                    : "border-gray-300 dark:border-gray-600"
                }`}
                placeholder="Enter group name"
                data-testid="group-name-input"
                aria-invalid={errors.name !== undefined}
                aria-describedby={errors.name && "group-name-error"}
              />
              {errors.name && (
                <p
                  id="group-name-error"
                  role="alert"
                  className="mt-1 break-words text-xs text-red-500"
                >
                  {errors.name}
                </p>
              )}
            </div>

            {/* Description field */}
            <div>
              <label
                htmlFor="group-description"
                className="mb-1 block text-sm font-medium text-gray-700 dark:text-gray-300"
              >
                Description
              </label>
              <textarea
                id="group-description"
                value={description}
                onChange={(e) => setDescription(e.target.value)}
                className="w-full rounded border border-gray-300 dark:border-gray-600 px-3 py-2 text-sm outline-none focus:ring-2 focus:ring-blue-500 dark:bg-gray-700 dark:text-gray-100 placeholder:text-gray-400 dark:placeholder:text-gray-500"
                placeholder="Optional description"
                rows={3}
                data-testid="group-description-input"
              />
            </div>
          </div>

          {/* Actions */}
          <div className="mt-6 flex justify-end gap-2">
            <button
              onClick={handleCancel}
              disabled={saving}
              className="rounded border border-gray-300 dark:border-gray-600 px-4 py-2 text-sm text-gray-700 dark:text-gray-300 hover:bg-gray-100 dark:hover:bg-gray-700 disabled:opacity-50"
              data-testid="group-cancel-button"
            >
              Cancel
            </button>
            <button
              onClick={handleSave}
              disabled={saving}
              className="rounded bg-blue-500 px-4 py-2 text-sm text-white hover:bg-blue-600 disabled:opacity-50"
              data-testid="group-save-button"
            >
              {saving ? "Saving..." : "Save"}
            </button>
          </div>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
};
