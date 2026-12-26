import { useState } from "react";
import { describe, it, expect } from "vitest";
import { act, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { createDefaultPreferences } from "@/lib/utils";
import type { Preferences } from "@/lib/types";
import { DataTab } from "../DataTab";

let preferences: Preferences;
let setPreferences: (preferences: Preferences) => void;

function Harness() {
  [preferences, setPreferences] = useState<Preferences>(() => ({
    ...createDefaultPreferences(),
    backupEnabled: true,
    backupIntervalHours: 24,
    maxBackups: 10,
  }));
  return <DataTab preferences={preferences} onChange={setPreferences} />;
}

const interval = () => screen.getByRole("spinbutton", { name: "Backup interval (hours)" });
const maxBackups = () => screen.getByRole("spinbutton", { name: "Maximum backups to keep" });

describe("DataTab", () => {
  it("lets a number be typed and keeps it in the range that the backend accepts", async () => {
    render(<Harness />);
    expect(interval()).toHaveAccessibleDescription("1 to 8760");
    expect(maxBackups()).toHaveAccessibleDescription("1 to 1000");

    await userEvent.clear(interval());
    // It does not snap back to a number while it is empty.
    expect(interval()).toHaveValue(null);
    await userEvent.type(interval(), "48");
    expect(interval()).toHaveValue(48);
    // Another tab can be opened without leaving the field first.
    expect(preferences.backupIntervalHours).toBe(48);

    for (const [text, value] of [
      ["99999", 8760],
      ["0", 1],
      ["2.6", 3],
      ["", 3],
    ] as const) {
      await userEvent.clear(interval());
      if (text) await userEvent.type(interval(), text);
      await userEvent.tab();
      expect(interval()).toHaveValue(value);
      expect(preferences.backupIntervalHours).toBe(value);
    }
  });

  it("shows a value that changes elsewhere, e.g. by a reset", () => {
    render(<Harness />);
    act(() => setPreferences({ ...preferences, maxBackups: 7 }));
    expect(maxBackups()).toHaveValue(7);
  });
});
