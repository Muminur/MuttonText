import React from "react";
import type { Preferences } from "@/lib/types";

interface ShortcutsTabProps {
  preferences: Preferences;
}

interface ShortcutFieldProps {
  id: string;
  label: string;
  value: string;
  description: string;
}

function ShortcutField({ id, label, value, description }: ShortcutFieldProps) {
  return (
    <div className="space-y-2">
      <label htmlFor={id} className="block text-sm font-medium text-gray-400 dark:text-gray-500">
        {label}
      </label>
      <input
        id={id}
        type="text"
        value={value}
        disabled
        aria-describedby={`${id}-description`}
        className="block w-full rounded border border-gray-300 dark:border-gray-600 bg-gray-100 dark:bg-gray-700 text-gray-900 dark:text-gray-100 px-3 py-2 text-sm opacity-60"
      />
      <p id={`${id}-description`} className="text-xs text-gray-500 dark:text-gray-400">
        {description}
        <strong className="font-medium"> Not available yet.</strong>
      </p>
    </div>
  );
}

/** Nothing registers these shortcuts yet, so they are shown but cannot be changed. */
export const ShortcutsTab: React.FC<ShortcutsTabProps> = ({ preferences }) => (
  <div className="space-y-6">
    <h3 className="text-lg font-medium text-gray-900 dark:text-gray-100">Shortcuts</h3>

    <div className="space-y-4">
      <ShortcutField
        id="picker-shortcut"
        label="Picker shortcut"
        value={preferences.pickerShortcut}
        description="Global shortcut to open the combo picker."
      />
      <ShortcutField
        id="combo-trigger-shortcut"
        label="Combo trigger shortcut"
        value={preferences.comboTriggerShortcut}
        description="Global shortcut to trigger combo expansion manually."
      />
    </div>
  </div>
);
