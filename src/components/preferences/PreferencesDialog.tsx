import React, { useCallback, useEffect, useRef, useState } from "react";
import * as Tabs from "@radix-ui/react-tabs";
import type { Preferences } from "@/lib/types";
import { usePreferencesStore } from "@/stores/preferencesStore";
import { startAction } from "@/lib/errors";
import { ConfirmDialog } from "../common/ConfirmDialog";
import { Modal } from "../common/Modal";
import { BehaviorTab } from "./BehaviorTab";
import { AppearanceTab } from "./AppearanceTab";
import { ShortcutsTab } from "./ShortcutsTab";
import { DataTab } from "./DataTab";
import { UpdatesTab } from "./UpdatesTab";
import { AdvancedTab } from "./AdvancedTab";

const TABS = [
  { id: "behavior", label: "Behavior" },
  { id: "appearance", label: "Appearance" },
  { id: "shortcuts", label: "Shortcuts" },
  { id: "data", label: "Data" },
  { id: "updates", label: "Updates" },
  { id: "advanced", label: "Advanced" },
] as const;

export type TabId = (typeof TABS)[number]["id"];

interface PreferencesDialogProps {
  isOpen: boolean;
  /** The tab to show when the dialog opens */
  initialTab?: TabId;
  onClose: () => void;
}

export const PreferencesDialog: React.FC<PreferencesDialogProps> = ({
  isOpen,
  initialTab = "behavior",
  onClose,
}) => {
  const {
    preferences,
    loading,
    loadError,
    error,
    loadPreferences,
    updatePreferences,
    resetPreferences,
  } = usePreferencesStore();

  const [activeTab, setActiveTab] = useState<TabId>(initialTab);
  const [draft, setDraft] = useState<Preferences | null>(null);
  const [saving, setSaving] = useState(false);
  const [confirmingReset, setConfirmingReset] = useState(false);
  const savedThemeRef = useRef<string | undefined>();

  useEffect(() => {
    if (isOpen) {
      // eslint-disable-next-line react-hooks/exhaustive-deps
      savedThemeRef.current = preferences?.theme;
      setActiveTab(initialTab);
      loadPreferences();
    }
    // intentionally omit preferences?.theme and initialTab — only capture on open
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [isOpen, loadPreferences]);

  const handleCancel = useCallback(() => {
    // The end of saving would close the dialog that has been opened in the meantime.
    if (saving) return;
    const root = document.documentElement;
    if (savedThemeRef.current === "dark") {
      root.classList.add("dark");
    } else if (savedThemeRef.current === "light") {
      root.classList.remove("dark");
    } else {
      // "system" or undefined — respect OS preference
      const isDark = window.matchMedia("(prefers-color-scheme: dark)").matches;
      if (isDark) root.classList.add("dark");
      else root.classList.remove("dark");
    }
    onClose();
  }, [saving, onClose]);

  useEffect(() => {
    if (isOpen && preferences) {
      setDraft({ ...preferences });
    }
  }, [isOpen, preferences]);

  const handleSave = async () => {
    if (!draft) return;
    setSaving(true);
    try {
      await updatePreferences(draft);
      onClose();
    } catch {
      // error is set in store
    } finally {
      setSaving(false);
    }
  };

  const handleReset = async () => {
    await resetPreferences();
    // The defaults are saved already; Cancel must not bring the old theme back
    savedThemeRef.current = usePreferencesStore.getState().preferences?.theme;
  };

  const renderTab = () => {
    if (!draft) return null;
    switch (activeTab) {
      case "behavior":
        return <BehaviorTab preferences={draft} onChange={setDraft} />;
      case "appearance":
        return <AppearanceTab preferences={draft} onChange={setDraft} />;
      case "shortcuts":
        return <ShortcutsTab preferences={draft} />;
      case "data":
        return <DataTab preferences={draft} onChange={setDraft} />;
      case "updates":
        return <UpdatesTab preferences={draft} onChange={setDraft} />;
      case "advanced":
        return <AdvancedTab preferences={draft} onChange={setDraft} />;
    }
  };

  return (
    <Modal
      open={isOpen}
      onClose={handleCancel}
      title="Preferences"
      description="Changes apply when you save them"
      className="h-[520px] w-[680px]"
    >
      {/* Body */}
      <Tabs.Root
        value={activeTab}
        onValueChange={(tab) => setActiveTab(tab as TabId)}
        orientation="vertical"
        className="flex flex-1 overflow-hidden"
      >
        <Tabs.List
          className="w-40 border-r border-gray-200 dark:border-gray-700 bg-gray-50 dark:bg-gray-900 py-2"
          aria-label="Preference categories"
        >
          {TABS.map((tab) => (
            <Tabs.Trigger
              key={tab.id}
              value={tab.id}
              className="block w-full px-4 py-2 text-left text-sm text-gray-600 transition-colors hover:bg-gray-100 focus-visible:-outline-offset-2 data-[state=active]:bg-blue-50 data-[state=active]:font-medium data-[state=active]:text-blue-700 dark:text-gray-400 dark:hover:bg-gray-800 dark:data-[state=active]:bg-blue-900/30 dark:data-[state=active]:text-blue-400"
            >
              {tab.label}
            </Tabs.Trigger>
          ))}
        </Tabs.List>

        <Tabs.Content value={activeTab} className="flex-1 overflow-y-auto p-6">
          {loading ? (
            <p className="text-sm text-gray-500">Loading preferences...</p>
          ) : loadError ? (
            <div role="alert" className="space-y-3 text-sm">
              <p className="text-red-500">The preferences could not be loaded: {loadError}</p>
              <button
                onClick={loadPreferences}
                className="rounded border border-gray-300 dark:border-gray-600 px-3 py-1.5 text-gray-600 dark:text-gray-400 hover:bg-gray-50 dark:hover:bg-gray-700"
              >
                Try again
              </button>
            </div>
          ) : (
            renderTab()
          )}
        </Tabs.Content>
      </Tabs.Root>

      {error && (
        <p
          role="alert"
          className="max-h-24 overflow-y-auto break-words px-6 py-2 text-sm text-red-500"
        >
          {error}
        </p>
      )}

      {/* Footer. Without the stored preferences, saving would overwrite them unseen. */}
      <div className="flex items-center justify-between border-t border-gray-200 dark:border-gray-700 px-6 py-3">
        <button
          onClick={() => setConfirmingReset(true)}
          disabled={loading || loadError !== null}
          className="rounded border border-gray-300 dark:border-gray-600 px-3 py-1.5 text-sm text-gray-600 dark:text-gray-400 hover:bg-gray-50 dark:hover:bg-gray-700 disabled:opacity-50"
        >
          Reset to Defaults
        </button>
        <div className="flex gap-2">
          <button
            onClick={handleCancel}
            disabled={saving}
            className="rounded border border-gray-300 dark:border-gray-600 px-4 py-1.5 text-sm text-gray-600 dark:text-gray-400 hover:bg-gray-50 dark:hover:bg-gray-700 disabled:opacity-50"
          >
            Cancel
          </button>
          <button
            onClick={handleSave}
            disabled={saving || loading || loadError !== null || !draft}
            className="rounded bg-blue-600 px-4 py-1.5 text-sm text-white hover:bg-blue-700 disabled:opacity-50"
          >
            {saving ? "Saving..." : "Save"}
          </button>
        </div>
      </div>

      <ConfirmDialog
        open={confirmingReset}
        title="Reset Preferences"
        description="Set all preferences back to their defaults, including the excluded applications? This is saved at once and cannot be undone."
        confirmLabel="Reset"
        onConfirm={() => startAction(handleReset())}
        onClose={() => setConfirmingReset(false)}
      />
    </Modal>
  );
};
