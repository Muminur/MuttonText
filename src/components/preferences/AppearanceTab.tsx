import React from "react";
import type { Preferences } from "@/lib/types";
import { useTheme } from "@/hooks/useTheme";
import { CheckboxField } from "./CheckboxField";

interface AppearanceTabProps {
  preferences: Preferences;
  onChange: (prefs: Preferences) => void;
}

export const AppearanceTab: React.FC<AppearanceTabProps> = ({ preferences, onChange }) => {
  const update = (partial: Partial<Preferences>) => {
    onChange({ ...preferences, ...partial });
  };

  useTheme(preferences.theme);

  return (
    <div className="space-y-6">
      <h3 className="text-lg font-medium text-gray-900 dark:text-gray-100">Appearance</h3>

      <div className="space-y-4">
        <div className="space-y-2">
          <span
            id="theme-label"
            className="block text-sm font-medium text-gray-700 dark:text-gray-300"
          >
            Theme
          </span>
          <div className="flex gap-3" role="group" aria-labelledby="theme-label">
            {(["system", "light", "dark"] as const).map((theme) => (
              <button
                key={theme}
                onClick={() => update({ theme })}
                aria-pressed={preferences.theme === theme}
                className={`flex-1 rounded border px-4 py-2 text-sm capitalize transition-colors ${
                  preferences.theme === theme
                    ? "border-blue-500 bg-blue-50 dark:bg-blue-900/30 text-blue-700 dark:text-blue-400"
                    : "border-gray-300 dark:border-gray-600 bg-white dark:bg-gray-700 text-gray-700 dark:text-gray-300 hover:bg-gray-50 dark:hover:bg-gray-600"
                }`}
              >
                {theme}
              </button>
            ))}
          </div>
        </div>

        <CheckboxField
          label="Show in system tray"
          description="Display an icon in the system notification area."
          checked={preferences.showSystemTray}
          onChange={(showSystemTray) => update({ showSystemTray })}
          unavailable
        />
        <CheckboxField
          label="Start at login"
          description="Launch MuttonText when you log in"
          checked={preferences.startAtLogin}
          onChange={(startAtLogin) => update({ startAtLogin })}
        />
        <CheckboxField
          label="Start minimized"
          description="Start minimized to the system tray."
          checked={preferences.startMinimized}
          onChange={(startMinimized) => update({ startMinimized })}
          unavailable
        />
      </div>
    </div>
  );
};
