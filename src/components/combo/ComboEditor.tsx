// ComboEditor - Dialog for creating/editing combos
import { useEffect, useRef, useState } from "react";
import { flushSync } from "react-dom";
import { useForm } from "react-hook-form";
import { zodResolver } from "@hookform/resolvers/zod";
import * as Dialog from "@radix-ui/react-dialog";
import * as Select from "@radix-ui/react-select";
import { X, ChevronDown, Check } from "lucide-react";
import { useGroupStore } from "../../stores/groupStore";
import { usePreferencesStore } from "../../stores/preferencesStore";
import { useReturnFocus } from "../../hooks/useReturnFocus";
import { createComboSchema } from "../../lib/schemas";
import { getErrorMessage } from "../../lib/errors";
import { getKeywordWarning } from "../../lib/tauri";
import { InsertVariableMenu } from "./InsertVariableMenu";
import { SnippetEditor } from "./SnippetEditor";
import type { Combo, CreateComboInput } from "../../lib/types";
import type { z } from "zod";

interface ComboEditorProps {
  open: boolean;
  combo?: Combo;
  /** If this rejects, the dialog shows the error and keeps the input */
  onSave: (data: CreateComboInput) => Promise<void> | void;
  onCancel: () => void;
}

type ComboFormData = z.infer<typeof createComboSchema>;

/** Where a new combo belongs: in the group that is selected in the sidebar */
function getInitialGroupId(): string {
  const { groups, selectedGroupId } = useGroupStore.getState();
  const group =
    groups.find(({ id }) => id === selectedGroupId) ??
    groups.find(({ isDefault }) => isDefault) ??
    groups[0];
  return group?.id ?? "";
}

function getInitialValues(combo: Combo | undefined): ComboFormData {
  if (combo) {
    const { name, description, keyword, snippet, groupId } = combo;
    const { matchingMode, caseSensitive, enabled } = combo;
    return {
      name,
      description,
      keyword,
      snippet,
      groupId,
      matchingMode,
      caseSensitive,
      enabled,
    };
  }
  const { preferences } = usePreferencesStore.getState();
  return {
    name: "",
    description: "",
    keyword: "",
    snippet: "",
    groupId: getInitialGroupId(),
    matchingMode: preferences?.defaultMatchingMode ?? "strict",
    caseSensitive: preferences?.defaultCaseSensitive ?? false,
    enabled: true,
  };
}

export function ComboEditor({ open, combo, onSave, onCancel }: ComboEditorProps) {
  const groups = useGroupStore((state) => state.groups);
  const returnFocus = useReturnFocus(open);
  const snippetRef = useRef<HTMLTextAreaElement>(null);
  const [submitting, setSubmitting] = useState(false);
  const [saveError, setSaveError] = useState<string | null>(null);
  const [keywordWarning, setKeywordWarning] = useState<string | null>(null);

  const {
    register,
    handleSubmit,
    formState: { errors, isSubmitted },
    reset,
    getValues,
    setValue,
    watch,
  } = useForm<ComboFormData>({
    resolver: zodResolver(createComboSchema),
    defaultValues: getInitialValues(combo),
  });
  // The fields that `register` handles are checked again like this by themselves.
  const change = (field: "snippet" | "groupId", value: string) =>
    setValue(field, value, { shouldDirty: true, shouldValidate: isSubmitted });
  const keyword = watch("keyword");
  /** Lets a screen reader read the message below a field together with the field */
  const messageProps = (field: keyof ComboFormData) =>
    errors[field] ? { "aria-invalid": true, "aria-describedby": `${field}-error` } : undefined;

  // The backend knows which keywords can be typed. An older answer must not
  // replace a newer one.
  useEffect(() => {
    let active = true;
    if (open) {
      getKeywordWarning(keyword)
        .then((warning) => active && setKeywordWarning(warning))
        .catch((error) => console.error("Failed to check the keyword:", error));
    }
    return () => {
      active = false;
    };
  }, [open, keyword]);

  // Only when the dialog opens: anything else would discard what has been typed.
  useEffect(() => {
    if (open) {
      setSaveError(null);
      reset(getInitialValues(combo));
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open, combo?.id, reset]);

  // The groups may be loaded after the dialog opened, and the chosen one may vanish.
  useEffect(() => {
    if (open && !groups.some(({ id }) => id === getValues("groupId"))) {
      setValue("groupId", getInitialGroupId());
    }
  }, [open, groups, getValues, setValue]);

  const onSubmit = async (data: ComboFormData) => {
    setSubmitting(true);
    setSaveError(null);
    try {
      await onSave(data);
    } catch (error) {
      setSaveError(getErrorMessage(error));
    } finally {
      setSubmitting(false);
    }
  };

  // The end of saving would close whatever editor has been opened in the meantime.
  const handleCancel = () => {
    if (!submitting) onCancel();
  };

  // Insert variable at cursor position in the snippet editor
  const insertVariable = (variable: string) => {
    const textarea = snippetRef.current;
    if (!textarea) return;
    textarea.focus();
    // This is deprecated, but nothing else can be undone like typing.
    if (document.execCommand?.("insertText", false, variable)) return;
    const { value, selectionStart, selectionEnd } = textarea;
    const newValue = value.slice(0, selectionStart) + variable + value.slice(selectionEnd);
    // The new text has to be in the field before the cursor can be put behind the variable.
    flushSync(() => change("snippet", newValue));
    const cursor = selectionStart + variable.length;
    textarea.setSelectionRange(cursor, cursor);
  };

  if (!open) return null;

  return (
    <Dialog.Root open={open} onOpenChange={(isOpen) => !isOpen && handleCancel()}>
      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 z-50 bg-black/50" />
        <Dialog.Content
          onCloseAutoFocus={returnFocus}
          className="fixed z-50 top-1/2 left-1/2 -translate-x-1/2 -translate-y-1/2 flex flex-col bg-white dark:bg-gray-800 rounded-lg shadow-xl w-[42rem] max-w-[95vw] max-h-[90vh]"
        >
          <div className="flex items-center justify-between px-6 pt-6">
            <Dialog.Title className="text-2xl font-bold text-gray-900 dark:text-gray-100">
              {combo ? "Edit Combo" : "Create Combo"}
            </Dialog.Title>
            <button
              onClick={handleCancel}
              className="p-1 text-gray-900 dark:text-gray-100 hover:bg-gray-100 dark:hover:bg-gray-700 rounded"
              aria-label="Close"
            >
              <X className="w-5 h-5" />
            </button>
          </div>
          <Dialog.Description className="text-gray-600 dark:text-gray-400 px-6 pt-2 pb-4">
            {combo ? "Update the combo details below" : "Create a new text expansion combo"}
          </Dialog.Description>

          {/* Only the fields scroll: the title and the buttons are always there. */}
          <form onSubmit={handleSubmit(onSubmit)} className="flex min-h-0 flex-col">
            <div className="space-y-4 overflow-y-auto px-6 pt-1 pb-4">
              {/* Name */}
              <div>
                <label
                  htmlFor="name"
                  className="block text-sm font-medium mb-1 text-gray-900 dark:text-gray-100"
                >
                  Name
                </label>
                <input
                  id="name"
                  type="text"
                  {...register("name")}
                  {...messageProps("name")}
                  className="w-full px-3 py-2 border border-gray-300 dark:border-gray-600 bg-white dark:bg-gray-700 text-gray-900 dark:text-gray-100 rounded-lg focus:outline-none focus:ring-2 focus:ring-blue-500"
                  placeholder="e.g., Email Signature"
                />
                {errors.name && (
                  <p id="name-error" className="text-red-500 text-sm mt-1">
                    {errors.name.message}
                  </p>
                )}
              </div>

              {/* Description */}
              <div>
                <label
                  htmlFor="description"
                  className="block text-sm font-medium mb-1 text-gray-900 dark:text-gray-100"
                >
                  Description
                </label>
                <input
                  id="description"
                  type="text"
                  {...register("description")}
                  {...messageProps("description")}
                  className="w-full px-3 py-2 border border-gray-300 dark:border-gray-600 bg-white dark:bg-gray-700 text-gray-900 dark:text-gray-100 rounded-lg focus:outline-none focus:ring-2 focus:ring-blue-500"
                  placeholder="Optional description"
                />
                {errors.description && (
                  <p id="description-error" className="text-red-500 text-sm mt-1">
                    {errors.description.message}
                  </p>
                )}
              </div>

              {/* Keyword */}
              <div>
                <label
                  htmlFor="keyword"
                  className="block text-sm font-medium mb-1 text-gray-900 dark:text-gray-100"
                >
                  Keyword *
                </label>
                <input
                  id="keyword"
                  type="text"
                  {...register("keyword")}
                  {...messageProps("keyword")}
                  className="w-full px-3 py-2 border border-gray-300 dark:border-gray-600 bg-white dark:bg-gray-700 text-gray-900 dark:text-gray-100 rounded-lg focus:outline-none focus:ring-2 focus:ring-blue-500 font-mono"
                  placeholder="e.g., sig (no spaces)"
                />
                {errors.keyword && (
                  <p id="keyword-error" className="text-red-500 text-sm mt-1">
                    {errors.keyword.message}
                  </p>
                )}
                {!errors.keyword && keywordWarning && (
                  <p role="status" className="text-yellow-700 dark:text-yellow-400 text-sm mt-1">
                    {keywordWarning}
                  </p>
                )}
              </div>

              {/* Snippet */}
              <div>
                <div className="flex items-center justify-between mb-1">
                  <label
                    htmlFor="snippet"
                    className="block text-sm font-medium text-gray-900 dark:text-gray-100"
                  >
                    Snippet *
                  </label>
                  <InsertVariableMenu onInsert={insertVariable} />
                </div>
                <SnippetEditor
                  id="snippet"
                  ref={snippetRef}
                  value={watch("snippet")}
                  onChange={(value) => change("snippet", value)}
                  placeholder="The text to expand..."
                  rows={6}
                  {...messageProps("snippet")}
                  className="w-full"
                />
                {errors.snippet && (
                  <p id="snippet-error" className="text-red-500 text-sm mt-1">
                    {errors.snippet.message}
                  </p>
                )}
              </div>

              {/* Group */}
              <div>
                <label
                  htmlFor="group"
                  className="block text-sm font-medium mb-1 text-gray-900 dark:text-gray-100"
                >
                  Group *
                </label>
                <Select.Root
                  value={watch("groupId")}
                  onValueChange={(value) => change("groupId", value)}
                >
                  <Select.Trigger
                    id="group"
                    className="w-full px-3 py-2 border border-gray-300 dark:border-gray-600 bg-white dark:bg-gray-700 text-gray-900 dark:text-gray-100 rounded-lg focus:outline-none focus:ring-2 focus:ring-blue-500 flex items-center justify-between"
                    aria-label="Group"
                    {...messageProps("groupId")}
                  >
                    <Select.Value />
                    <Select.Icon>
                      <ChevronDown className="w-4 h-4" />
                    </Select.Icon>
                  </Select.Trigger>
                  <Select.Portal>
                    <Select.Content className="z-50 bg-white dark:bg-gray-800 border border-gray-200 dark:border-gray-600 rounded-lg shadow-lg">
                      <Select.Viewport className="p-1">
                        {groups.map((group) => (
                          <Select.Item
                            key={group.id}
                            value={group.id}
                            className="px-3 py-2 outline-none data-[highlighted]:bg-gray-100 dark:data-[highlighted]:bg-gray-700 rounded cursor-pointer flex items-center justify-between dark:text-gray-100"
                          >
                            <Select.ItemText>{group.name}</Select.ItemText>
                            <Select.ItemIndicator>
                              <Check className="w-4 h-4" />
                            </Select.ItemIndicator>
                          </Select.Item>
                        ))}
                      </Select.Viewport>
                    </Select.Content>
                  </Select.Portal>
                </Select.Root>
                {errors.groupId && (
                  <p id="groupId-error" className="text-red-500 text-sm mt-1">
                    {errors.groupId.message}
                  </p>
                )}
              </div>

              {/* Matching Mode */}
              <div role="radiogroup" aria-labelledby="matching-mode-label">
                <span
                  id="matching-mode-label"
                  className="block text-sm font-medium mb-2 text-gray-900 dark:text-gray-100"
                >
                  Matching Mode *
                </span>
                <div className="space-y-2">
                  <label className="flex items-center gap-2">
                    <input
                      type="radio"
                      {...register("matchingMode")}
                      value="strict"
                      className="w-4 h-4"
                    />
                    <span className="text-sm text-gray-700 dark:text-gray-300">
                      Strict (match after word boundary)
                    </span>
                  </label>
                  <label className="flex items-center gap-2">
                    <input
                      type="radio"
                      {...register("matchingMode")}
                      value="loose"
                      className="w-4 h-4"
                    />
                    <span className="text-sm text-gray-700 dark:text-gray-300">
                      Loose (match anywhere)
                    </span>
                  </label>
                </div>
              </div>

              {/* Options */}
              <div className="space-y-2">
                <label className="flex items-center gap-2">
                  <input type="checkbox" {...register("caseSensitive")} className="w-4 h-4" />
                  <span className="text-sm text-gray-700 dark:text-gray-300">Case Sensitive</span>
                </label>
                <label className="flex items-center gap-2">
                  <input type="checkbox" {...register("enabled")} className="w-4 h-4" />
                  <span className="text-sm text-gray-700 dark:text-gray-300">Enabled</span>
                </label>
              </div>
            </div>

            {saveError && (
              <p
                role="alert"
                className="max-h-24 overflow-y-auto break-words text-red-500 text-sm px-6 py-2"
              >
                {saveError}
              </p>
            )}

            {/* Actions */}
            <div className="flex justify-end gap-2 px-6 py-4 border-t border-gray-200 dark:border-gray-700">
              <button
                type="button"
                onClick={handleCancel}
                disabled={submitting}
                className="px-4 py-2 border border-gray-300 dark:border-gray-600 rounded-lg hover:bg-gray-50 dark:hover:bg-gray-700 text-gray-900 dark:text-gray-100 disabled:opacity-50"
              >
                Cancel
              </button>
              <button
                type="submit"
                disabled={submitting}
                className="px-4 py-2 bg-blue-600 text-white rounded-lg hover:bg-blue-700 disabled:bg-gray-400"
              >
                {submitting ? "Saving..." : "Save"}
              </button>
            </div>
          </form>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}
