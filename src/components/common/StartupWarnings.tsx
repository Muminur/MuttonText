import { useEffect, useState } from "react";
import { getStartupWarnings } from "@/lib/tauri";

/** Some problems of the expansion engine only show up a while after the start. */
const POLL_INTERVAL_MS = 5000;

/**
 * Banner about problems that were found while the app started, e.g. a damaged file,
 * and about those that the expansion engine has at the moment.
 */
export function StartupWarnings() {
  const [current, setCurrent] = useState<string[]>([]);
  const [dismissed, setDismissed] = useState<string[]>([]);

  useEffect(() => {
    let active = true;
    let failed = false;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const update = async () => {
      try {
        const messages = await getStartupWarnings();
        if (!active) return;
        setCurrent(messages);
        // A problem that comes back is a new one.
        setDismissed((texts) => texts.filter((text) => messages.includes(text)));
      } catch (error) {
        if (!failed) console.error("Failed to get the startup warnings:", error);
        failed = true;
      }
      // Not an interval: the answers could overtake each other.
      if (active) timer = setTimeout(update, POLL_INTERVAL_MS);
    };
    update();
    return () => {
      active = false;
      clearTimeout(timer);
    };
  }, []);

  const warnings = current.filter((text) => !dismissed.includes(text));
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
        onClick={() => setDismissed(current)}
        className="ml-3 px-3 py-1 bg-black/20 rounded hover:bg-black/30 text-sm font-medium whitespace-nowrap"
      >
        Dismiss
      </button>
    </div>
  );
}
