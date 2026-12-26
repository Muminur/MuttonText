import React, { useCallback, useEffect, useRef, useState } from "react";
import { XIcon } from "lucide-react";
import type { Preferences } from "@/lib/types";
import { usePreferencesStore } from "@/stores/preferencesStore";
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

type TabId = (typeof TABS)[number]["id"];

interface PreferencesDialogProps {
  isOpen: boolean;
  onClose: () => void;
}

export const PreferencesDialog: React.FC<PreferencesDialogProps> = ({ isOpen, onClose }) => {
  const {
    preferences,
    loading,
    loadError,
    error,
    loadPreferences,
    updatePreferences,
    resetPreferences,
  } = usePreferencesStore();

  const [activeTab, setActiveTab] = useState<TabId>("behavior");
  const [draft, setDraft] = useState<Preferences | null>(null);
  const [saving, setSaving] = useState(false);
  const savedThemeRef = useRef<string | undefined>();

  useEffect(() => {
    if (isOpen) {
      // eslint-disable-next-line react-hooks/exhaustive-deps
      savedThemeRef.current = preferences?.theme;
      loadPreferences();
    }
    // intentionally omit preferences?.theme — only capture on open
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [isOpen, loadPreferences]);

  const handleCancel = useCallback(() => {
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
  }, [onClose]);

  useEffect(() => {
    if (isOpen && preferences) {
      setDraft({ ...preferences });
    }
  }, [isOpen, preferences]);

  if (!isOpen) return null;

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
    try {
      await resetPreferences();
      // The defaults are saved already; Cancel must not bring the old theme back
      savedThemeRef.current = usePreferencesStore.getState().preferences?.theme;
    } catch {
      // error is set in store
    }
  };

  const handleKeyDown = (e: React.KeyboardEvent) => {
    if (e.key === "Escape") {
      handleCancel();
    }
  };

  const renderTab = () => {
    if (!draft) return null;
    switch (activeTab) {
      case "behavior":
        return <BehaviorTab preferences={draft} onChange={setDraft} />;
      case "appearance":
        return <AppearanceTab preferences={draft} onChange={setDraft} />;
      case "shortcuts":
        return <ShortcutsTab preferences={draft} onChange={setDraft} />;
      case "data":
        return <DataTab preferences={draft} onChange={setDraft} />;
      case "updates":
        return <UpdatesTab preferences={draft} onChange={setDraft} />;
      case "advanced":
        return <AdvancedTab preferences={draft} onChange={setDraft} />;
    }
  };

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/50"
      onKeyDown={handleKeyDown}
      role="dialog"
      aria-modal="true"
      aria-label="Preferences"
    >
      <div className="flex h-[520px] w-[680px] flex-col rounded-lg bg-white dark:bg-gray-800 shadow-xl">
        {/* Header */}
        <div className="flex items-center justify-between border-b border-gray-200 dark:border-gray-700 px-6 py-4">
          <h2 className="text-lg font-semibold text-gray-900 dark:text-gray-100">Preferences</h2>
          <button
            onClick={handleCancel}
            className="rounded p-1 text-gray-400 hover:bg-gray-100 dark:hover:bg-gray-700 hover:text-gray-600 dark:hover:text-gray-300"
            aria-label="Close"
          >
            <XIcon size={18} />
          </button>
        </div>

        {/* Body */}
        <div className="flex flex-1 overflow-hidden">
          {/* Tab sidebar */}
          <nav
            className="w-40 border-r border-gray-200 dark:border-gray-700 bg-gray-50 dark:bg-gray-900 py-2"
            role="tablist"
            aria-label="Preference categories"
            aria-orientation="vertical"
          >
            {TABS.map((tab) => (
              <button
                key={tab.id}
                onClick={() => setActiveTab(tab.id)}
                role="tab"
                aria-selected={activeTab === tab.id}
                aria-controls={`tabpanel-${tab.id}`}
                id={`tab-${tab.id}`}
                className={`block w-full px-4 py-2 text-left text-sm transition-colors ${
                  activeTab === tab.id
                    ? "bg-blue-50 dark:bg-blue-900/30 font-medium text-blue-700 dark:text-blue-400"
                    : "text-gray-600 dark:text-gray-400 hover:bg-gray-100 dark:hover:bg-gray-800"
                }`}
              >
                {tab.label}
              </button>
            ))}
          </nav>

          {/* Tab content */}
          <div
            className="flex-1 overflow-y-auto p-6"
            role="tabpanel"
            id={`tabpanel-${activeTab}`}
            aria-labelledby={`tab-${activeTab}`}
          >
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
          </div>
        </div>

        {error && (
          <p role="alert" className="px-6 py-2 text-sm text-red-500">
            {error}
          </p>
        )}

        {/* Footer. Without the stored preferences, saving would overwrite them unseen. */}
        <div className="flex items-center justify-between border-t border-gray-200 dark:border-gray-700 px-6 py-3">
          <button
            onClick={handleReset}
            disabled={loading || loadError !== null}
            className="rounded border border-gray-300 dark:border-gray-600 px-3 py-1.5 text-sm text-gray-600 dark:text-gray-400 hover:bg-gray-50 dark:hover:bg-gray-700 disabled:opacity-50"
          >
            Reset to Defaults
          </button>
          <div className="flex gap-2">
            <button
              onClick={handleCancel}
              className="rounded border border-gray-300 dark:border-gray-600 px-4 py-1.5 text-sm text-gray-600 dark:text-gray-400 hover:bg-gray-50 dark:hover:bg-gray-700"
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
      </div>
    </div>
  );
};
