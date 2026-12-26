import React, { useEffect, useState } from "react";
import type { Preferences } from "@/lib/types";
import { BACKUP_INTERVAL_HOURS, MAX_BACKUPS } from "@/lib/schemas";
import { CheckboxField } from "./CheckboxField";

interface NumberFieldProps {
  id: string;
  label: string;
  value: number;
  limits: { min: number; max: number };
  onChange: (value: number) => void;
}

/** Any text can be typed; when the field is left, it becomes a number that is allowed. */
function NumberField({ id, label, value, limits: { min, max }, onChange }: NumberFieldProps) {
  const [text, setText] = useState(String(value));

  useEffect(() => setText(String(value)), [value]);

  const handleChange = (newText: string) => {
    setText(newText);
    const number = Number(newText);
    // Leaving the tab does not always leave the field first, so do not wait for that.
    if (newText !== "" && Number.isInteger(number) && number >= min && number <= max) {
      onChange(number);
    }
  };

  const handleBlur = () => {
    const allowed = text === "" ? value : Math.min(max, Math.max(min, Math.round(Number(text))));
    setText(String(allowed));
    if (allowed !== value) onChange(allowed);
  };

  return (
    <div className="space-y-2">
      <label htmlFor={id} className="block text-sm font-medium text-gray-700 dark:text-gray-300">
        {label}
      </label>
      <input
        id={id}
        type="number"
        min={min}
        max={max}
        value={text}
        onChange={(e) => handleChange(e.target.value)}
        onBlur={handleBlur}
        aria-describedby={`${id}-range`}
        className="block w-32 rounded border border-gray-300 dark:border-gray-600 bg-white dark:bg-gray-700 text-gray-900 dark:text-gray-100 px-3 py-2 text-sm focus:border-blue-500"
      />
      <p id={`${id}-range`} className="text-xs text-gray-500 dark:text-gray-400">
        {min} to {max}
      </p>
    </div>
  );
}

interface DataTabProps {
  preferences: Preferences;
  onChange: (prefs: Preferences) => void;
}

export const DataTab: React.FC<DataTabProps> = ({ preferences, onChange }) => {
  const update = (partial: Partial<Preferences>) => {
    onChange({ ...preferences, ...partial });
  };

  return (
    <div className="space-y-6">
      <h3 className="text-lg font-medium text-gray-900 dark:text-gray-100">Data & Backups</h3>

      <div className="space-y-4">
        <CheckboxField
          label="Enable automatic backups"
          description="Automatically back up your combos"
          checked={preferences.backupEnabled}
          onChange={(backupEnabled) => update({ backupEnabled })}
        />

        {preferences.backupEnabled && (
          <>
            <NumberField
              id="backup-interval"
              label="Backup interval (hours)"
              value={preferences.backupIntervalHours}
              limits={BACKUP_INTERVAL_HOURS}
              onChange={(backupIntervalHours) => update({ backupIntervalHours })}
            />
            <NumberField
              id="max-backups"
              label="Maximum backups to keep"
              value={preferences.maxBackups}
              limits={MAX_BACKUPS}
              onChange={(maxBackups) => update({ maxBackups })}
            />
          </>
        )}

        <div className="rounded border border-gray-200 dark:border-gray-600 bg-gray-50 dark:bg-gray-900 p-3">
          <p className="text-xs text-gray-500 dark:text-gray-400">
            Data is stored in the application data directory. Backups are saved alongside your combo
            data.
          </p>
        </div>
      </div>
    </div>
  );
};
