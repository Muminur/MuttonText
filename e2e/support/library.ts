// The library that the fake backend starts with. The screenshots show it too, so it
// looks like one of a real user. The person and the places are invented, and the
// addresses and numbers are reserved for examples.
import type { Combo, ComboLibrary, Group, Preferences } from "../../src/lib/types";

/** IDs have to look like those of the backend, because the forms validate them. */
export const guid = (kind: "a" | "b" | "c", number: number) =>
  `${kind.repeat(8)}-0000-4000-8000-${String(number).padStart(12, "0")}`;

export const GROUP_IDS = {
  default: guid("a", 1),
  work: guid("a", 2),
  personal: guid("a", 3),
  code: guid("a", 4),
};

const CREATED = "2026-09-14T08:30:00Z";

function group(id: string, name: string, description: string): Group {
  return {
    id,
    name,
    description,
    enabled: true,
    isDefault: id === GROUP_IDS.default,
    createdAt: CREATED,
    modifiedAt: CREATED,
  };
}

type ComboSeed = Pick<Combo, "name" | "keyword" | "snippet" | "groupId"> & Partial<Combo>;

function combo(number: number, seed: ComboSeed): Combo {
  return {
    id: guid("b", number),
    description: "",
    matchingMode: "strict",
    caseSensitive: false,
    enabled: true,
    useCount: 0,
    lastUsed: null,
    createdAt: CREATED,
    modifiedAt: CREATED,
    ...seed,
  };
}

const SIGNATURE = `Best regards,
Alex Morgan
Product Designer, Example Studio
alex@example.com`;

const OUT_OF_OFFICE = `Thank you for your message. I am out of the office and back on #{dateTime:+7d:%d.%m.%Y}.
For anything urgent, please write to team@example.com.`;

const MEETING_NOTES = `Meeting notes, #{date}

Attendees:
Decisions:
Next steps:`;

/** A new copy every time, because the fake backend changes it */
export function sampleLibrary(): Pick<ComboLibrary, "groups" | "combos"> {
  return {
    groups: [
      group(GROUP_IDS.default, "Default", ""),
      group(GROUP_IDS.work, "Work", "Mail and meetings"),
      group(GROUP_IDS.personal, "Personal", "Addresses and greetings"),
      group(GROUP_IDS.code, "Code", "Reviews and Markdown"),
    ],
    combos: [
      combo(1, {
        name: "Email signature",
        description: "Full signature for new mails",
        keyword: "mysig",
        snippet: SIGNATURE,
        groupId: GROUP_IDS.work,
        useCount: 214,
        lastUsed: "2026-12-22T15:04:00Z",
      }),
      combo(2, {
        name: "Out of office",
        keyword: "ooo",
        snippet: OUT_OF_OFFICE,
        groupId: GROUP_IDS.work,
        useCount: 6,
        lastUsed: "2026-12-18T16:40:00Z",
      }),
      combo(3, {
        name: "Meeting notes",
        description: "Template with today's date",
        keyword: "mnotes",
        snippet: MEETING_NOTES,
        groupId: GROUP_IDS.work,
        useCount: 48,
        lastUsed: "2026-12-21T09:01:00Z",
      }),
      combo(4, {
        name: "Invoice reminder",
        keyword: "invrem",
        snippet:
          "A short reminder that our invoice is due. If you have already paid it, thank you!",
        groupId: GROUP_IDS.work,
        enabled: false,
        useCount: 3,
        lastUsed: "2026-10-05T11:20:00Z",
      }),
      combo(5, {
        name: "Home address",
        keyword: "myaddr",
        snippet: "42 Example Street\nSpringfield 12345",
        groupId: GROUP_IDS.personal,
        useCount: 31,
        lastUsed: "2026-12-12T19:25:00Z",
      }),
      combo(6, {
        name: "Phone number",
        keyword: "myphone",
        snippet: "+1 202-555-0143",
        groupId: GROUP_IDS.personal,
        useCount: 57,
        lastUsed: "2026-12-20T10:12:00Z",
      }),
      combo(7, {
        name: "Birthday wishes",
        keyword: "hbd",
        snippet: "Happy birthday! I hope you have a wonderful day.",
        groupId: GROUP_IDS.personal,
        useCount: 12,
        lastUsed: "2026-11-30T07:45:00Z",
      }),
      combo(8, {
        name: "Today's date",
        keyword: "tdate",
        snippet: "#{date}",
        groupId: GROUP_IDS.default,
        useCount: 163,
        lastUsed: "2026-12-22T13:37:00Z",
      }),
      combo(9, {
        name: "Date and time",
        keyword: "tstamp",
        snippet: "#{dateTime:%d.%m.%Y %H:%M}",
        groupId: GROUP_IDS.default,
        useCount: 74,
        lastUsed: "2026-12-19T17:55:00Z",
      }),
      combo(10, {
        name: "Markdown link",
        description: "Links the address on the clipboard",
        keyword: "mdlink",
        snippet: "[link](#{clipboard})",
        groupId: GROUP_IDS.code,
        useCount: 89,
        lastUsed: "2026-12-22T11:10:00Z",
      }),
      combo(11, {
        name: "Review approval",
        keyword: "lgtm",
        snippet:
          "Looks good to me, thank you! I left one small note that does not block the merge.",
        groupId: GROUP_IDS.code,
        enabled: false,
      }),
    ],
  };
}

/** What `Preferences::default_on(Platform::Linux)` returns */
export function defaultPreferences(): Preferences {
  return {
    enabled: true,
    playSound: false,
    showSystemTray: true,
    startAtLogin: false,
    startMinimized: false,
    defaultMatchingMode: "strict",
    defaultCaseSensitive: false,
    comboTriggerShortcut: "",
    pickerShortcut: "Ctrl+Shift+Space",
    pasteMethod: "clipboard",
    theme: "system",
    backupEnabled: true,
    backupIntervalHours: 24,
    maxBackups: 10,
    autoCheckUpdates: true,
    excludedApps: [],
    skippedUpdateVersion: null,
  };
}
