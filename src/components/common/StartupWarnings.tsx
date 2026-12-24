import { useEffect, useState } from "react";
import { getStartupWarnings } from "@/lib/tauri";

/** Banner about problems that were found while the app started, e.g. a damaged file. */
export function StartupWarnings() {
  const [warnings, setWarnings] = useState<string[]>([]);

  useEffect(() => {
    let active = true;
    getStartupWarnings()
      .then((messages) => active && setWarnings(messages))
      .catch((error) => console.error("Failed to get the startup warnings:", error));
    return () => {
      active = false;
    };
  }, []);

  if (warnings.length === 0) return null;

  return (
    <div
      role="alert"
      className="bg-yellow-500/90 text-black px-4 py-2 text-sm flex items-center justify-between"
    >
      <ul className="space-y-1 min-w-0 break-words">
        {warnings.map((warning, index) => (
          <li key={index}>{warning}</li>
        ))}
      </ul>
      <button
        onClick={() => setWarnings([])}
        className="ml-3 px-3 py-1 bg-black/20 rounded hover:bg-black/30 text-sm font-medium whitespace-nowrap"
      >
        Dismiss
      </button>
    </div>
  );
}
