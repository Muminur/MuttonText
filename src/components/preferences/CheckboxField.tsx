import React, { useId } from "react";

interface CheckboxFieldProps {
  label: string;
  description: string;
  checked: boolean;
  onChange: (checked: boolean) => void;
  /** The setting is stored, but nothing uses it yet. */
  unavailable?: boolean;
}

export const CheckboxField: React.FC<CheckboxFieldProps> = ({
  label,
  description,
  checked,
  onChange,
  unavailable = false,
}) => {
  const descriptionId = useId();
  return (
    <label className="flex items-center gap-3">
      <input
        type="checkbox"
        checked={checked}
        onChange={(e) => onChange(e.target.checked)}
        disabled={unavailable}
        aria-label={label}
        aria-describedby={descriptionId}
        className="h-4 w-4 rounded border-gray-300 text-blue-600 disabled:opacity-50"
      />
      <div>
        <span
          className={`text-sm font-medium ${
            unavailable ? "text-gray-400 dark:text-gray-500" : "text-gray-700 dark:text-gray-300"
          }`}
        >
          {label}
        </span>
        <p id={descriptionId} className="text-xs text-gray-500 dark:text-gray-400">
          {description}
          {unavailable && <strong className="font-medium"> Not available yet.</strong>}
        </p>
      </div>
    </label>
  );
};
