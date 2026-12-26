import { useEffect, useState } from "react";
import { checkAccessibility, requestAccessibility } from "@/lib/tauri";
import { getErrorMessage } from "@/lib/errors";

export function AccessibilityBanner() {
  const [granted, setGranted] = useState(true);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let interval: number | undefined;

    const check = async () => {
      try {
        const result = await checkAccessibility();
        setGranted(result);
        if (result && interval) {
          clearInterval(interval);
          interval = undefined;
        }
      } catch {
        // Not on macOS or command not available
        setGranted(true);
      }
    };

    check();
    interval = window.setInterval(check, 3000);
    return () => {
      if (interval) clearInterval(interval);
    };
  }, []);

  if (granted) return null;

  const handleRequest = async () => {
    setError(null);
    try {
      await requestAccessibility();
    } catch (error) {
      setError(getErrorMessage(error));
    }
  };

  return (
    <div className="bg-yellow-500/90 text-black px-4 py-2 text-sm flex items-center justify-between">
      <span>
        Accessibility permission required. Grant access in{" "}
        <strong>System Settings → Privacy & Security → Accessibility</strong>.
        {error && <span role="alert"> The settings could not be opened: {error}</span>}
      </span>
      <button
        onClick={handleRequest}
        className="ml-3 px-3 py-1 bg-black/20 rounded hover:bg-black/30 text-sm font-medium whitespace-nowrap"
      >
        Open Settings
      </button>
    </div>
  );
}
