import React from "react";
import type { Preferences } from "@/lib/types";
import { CheckboxField } from "./CheckboxField";

interface BehaviorTabProps {
  preferences: Preferences;
  onChange: (prefs: Preferences) => void;
}

export const BehaviorTab: React.FC<BehaviorTabProps> = ({ preferences, onChange }) => {
  const update = (partial: Partial<Preferences>) => {
    onChange({ ...preferences, ...partial });
  };

  return (
    <div className="space-y-6">
      <h3 className="text-lg font-medium text-gray-900 dark:text-gray-100">Behavior</h3>

      <div className="space-y-4">
        <CheckboxField
          label="Enable snippet expansion"
          description="Globally enable or disable combo expansion"
          checked={preferences.enabled}
          onChange={(enabled) => update({ enabled })}
        />
        <CheckboxField
          label="Play sound on expansion"
          description="Play a sound when a combo is triggered"
          checked={preferences.playSound}
          onChange={(playSound) => update({ playSound })}
        />

        <div className="space-y-2">
          <label
            htmlFor="default-matching-mode"
            className="block text-sm font-medium text-gray-700 dark:text-gray-300"
          >
            Default matching mode
          </label>
          <select
            id="default-matching-mode"
            value={preferences.defaultMatchingMode}
            onChange={(e) => update({ defaultMatchingMode: e.target.value as "strict" | "loose" })}
            className="block w-full rounded border border-gray-300 dark:border-gray-600 bg-white dark:bg-gray-700 text-gray-900 dark:text-gray-100 px-3 py-2 text-sm focus:border-blue-500"
          >
            <option value="strict">Strict (word boundary)</option>
            <option value="loose">Loose (match anywhere)</option>
          </select>
          <p className="text-xs text-gray-500 dark:text-gray-400">
            Default matching mode for new combos
          </p>
        </div>

        <CheckboxField
          label="Case-sensitive by default"
          description="Default case sensitivity for new combos"
          checked={preferences.defaultCaseSensitive}
          onChange={(defaultCaseSensitive) => update({ defaultCaseSensitive })}
        />
      </div>
    </div>
  );
};
