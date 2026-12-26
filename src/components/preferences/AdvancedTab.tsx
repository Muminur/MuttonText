import React, { useEffect, useState } from "react";
import { getEngineStatus } from "@/lib/tauri";
import type { PasteMethod, Preferences } from "@/lib/types";
import { isMacOS } from "@/lib/utils";

interface AdvancedTabProps {
  preferences: Preferences;
  onChange: (prefs: Preferences) => void;
}

/** What the values do, see `substitution.rs`. On each system, two of them do the same. */
function getPasteMethods(selected: PasteMethod): { value: PasteMethod; label: string }[] {
  const mac = isMacOS();
  const methods: { value: PasteMethod; label: string }[] = [
    { value: "clipboard", label: `Paste from the clipboard (${mac ? "Cmd" : "Ctrl"}+V)` },
    { value: "simulateKeystrokes", label: `Type the text (${mac ? "key presses" : "xdotool"})` },
  ];
  if (selected === "xdotoolType") {
    methods.push({
      value: "xdotoolType",
      label: mac ? "AppleScript (same as the clipboard)" : "xdotool (same as typing)",
    });
  }
  return methods;
}

export const AdvancedTab: React.FC<AdvancedTabProps> = ({ preferences, onChange }) => {
  const [newApp, setNewApp] = useState("");
  const [exclusionsSupported, setExclusionsSupported] = useState(true);

  useEffect(() => {
    let active = true;
    getEngineStatus()
      .then((status) => active && setExclusionsSupported(status.exclusionsSupported))
      .catch((error) => console.error("Failed to get the engine status:", error));
    return () => {
      active = false;
    };
  }, []);

  const update = (partial: Partial<Preferences>) => {
    onChange({ ...preferences, ...partial });
  };

  const handleAddApp = () => {
    const trimmed = newApp.trim();
    if (trimmed && !preferences.excludedApps.includes(trimmed)) {
      update({ excludedApps: [...preferences.excludedApps, trimmed] });
      setNewApp("");
    }
  };

  const handleRemoveApp = (app: string) => {
    update({ excludedApps: preferences.excludedApps.filter((a) => a !== app) });
  };

  const handleKeyDown = (e: React.KeyboardEvent) => {
    if (e.key === "Enter") {
      e.preventDefault();
      handleAddApp();
    }
  };

  return (
    <div className="space-y-6">
      <h3 className="text-lg font-medium text-gray-900 dark:text-gray-100">Advanced</h3>

      <div className="space-y-4">
        <div className="space-y-2">
          <label
            htmlFor="paste-method"
            className="block text-sm font-medium text-gray-700 dark:text-gray-300"
          >
            Paste method
          </label>
          <select
            id="paste-method"
            aria-describedby="paste-method-note"
            value={preferences.pasteMethod}
            onChange={(e) => update({ pasteMethod: e.target.value as PasteMethod })}
            className="block w-full rounded border border-gray-300 dark:border-gray-600 bg-white dark:bg-gray-700 text-gray-900 dark:text-gray-100 px-3 py-2 text-sm focus:border-blue-500"
          >
            {getPasteMethods(preferences.pasteMethod).map(({ value, label }) => (
              <option key={value} value={value}>
                {label}
              </option>
            ))}
          </select>
          <p id="paste-method-note" className="text-xs text-gray-500 dark:text-gray-400">
            How expanded text is inserted. Pasting uses the clipboard for a moment and then puts
            back what you had copied. Typing is slower,{" "}
            {isMacOS()
              ? "and some applications treat a line break like the Enter key."
              : "sends every line break as the Enter key, and can produce wrong characters that your keyboard layout does not have."}
          </p>
        </div>

        <div className="space-y-2">
          <label
            htmlFor="excluded-app"
            className="block text-sm font-medium text-gray-700 dark:text-gray-300"
          >
            Excluded applications
          </label>
          <p id="excluded-apps-note" className="text-xs text-gray-500 dark:text-gray-400">
            {exclusionsSupported
              ? "Combos will not expand in these applications."
              : "This is not available on this system yet: combos expand in every application."}
          </p>

          <div className="flex gap-2">
            <input
              id="excluded-app"
              aria-describedby="excluded-apps-note"
              type="text"
              value={newApp}
              onChange={(e) => setNewApp(e.target.value)}
              onKeyDown={handleKeyDown}
              placeholder="Application name (e.g. keepassxc)"
              className="flex-1 rounded border border-gray-300 dark:border-gray-600 bg-white dark:bg-gray-700 text-gray-900 dark:text-gray-100 px-3 py-2 text-sm focus:border-blue-500 focus:outline-none"
            />
            <button
              onClick={handleAddApp}
              disabled={!newApp.trim()}
              className="rounded bg-blue-600 px-3 py-2 text-sm text-white hover:bg-blue-700 disabled:opacity-50"
            >
              Add
            </button>
          </div>

          {preferences.excludedApps.length > 0 ? (
            <ul className="space-y-1">
              {preferences.excludedApps.map((app) => (
                <li
                  key={app}
                  className="flex items-center justify-between rounded border border-gray-200 dark:border-gray-600 bg-gray-50 dark:bg-gray-900 text-gray-900 dark:text-gray-100 px-3 py-1.5 text-sm"
                >
                  <span className="min-w-0 break-words">{app}</span>
                  <button
                    onClick={() => handleRemoveApp(app)}
                    aria-label={`Remove ${app}`}
                    className="ml-3 text-red-500 hover:text-red-700 dark:hover:text-red-400"
                  >
                    Remove
                  </button>
                </li>
              ))}
            </ul>
          ) : (
            <p className="text-xs italic text-gray-400">No excluded applications</p>
          )}
        </div>
      </div>
    </div>
  );
};
