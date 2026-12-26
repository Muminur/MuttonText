// Zod schemas for runtime validation of data models
import { z } from "zod";

// zod 4 compiles validators with `new Function`, which the CSP in tauri.conf.json blocks.
z.config({ jitless: true });

/**
 * Matching mode enum
 */
export const matchingModeSchema = z.enum(["strict", "loose"]);

/**
 * Paste method enum
 */
export const pasteMethodSchema = z.enum(["clipboard", "simulateKeystrokes", "xdotoolType"]);

/**
 * Theme enum
 */
export const themeSchema = z.enum(["system", "light", "dark"]);

/**
 * Combo schema with full validation.
 *
 * IDs are checked with z.guid() (any 8-4-4-4-12 hex), not z.uuid(): the backend
 * accepts any such value from imported files, including non-RFC variants.
 */
export const comboSchema = z.object({
  id: z.guid(),
  name: z.string(),
  description: z.string(),
  keyword: z.string(),
  snippet: z.string(),
  groupId: z.guid(),
  matchingMode: matchingModeSchema,
  caseSensitive: z.boolean(),
  enabled: z.boolean(),
  useCount: z.number().int().min(0),
  lastUsed: z.string().nullable(),
  createdAt: z.string(),
  modifiedAt: z.string(),
});

/**
 * Group schema with full validation
 */
export const groupSchema = z.object({
  id: z.guid(),
  name: z.string(),
  description: z.string(),
  enabled: z.boolean(),
  isDefault: z.boolean(),
  createdAt: z.string(),
  modifiedAt: z.string(),
});

/**
 * Combo library schema
 */
export const comboLibrarySchema = z.object({
  version: z.string(),
  groups: z.array(groupSchema),
  combos: z.array(comboSchema),
});

/** The limits of the backend, see `PreferencesManager::validate` */
export const BACKUP_INTERVAL_HOURS = { min: 1, max: 8760 };
export const MAX_BACKUPS = { min: 1, max: 1000 };

/**
 * Preferences schema
 */
export const preferencesSchema = z.object({
  enabled: z.boolean(),
  playSound: z.boolean(),
  showSystemTray: z.boolean(),
  startAtLogin: z.boolean(),
  startMinimized: z.boolean(),
  defaultMatchingMode: matchingModeSchema,
  defaultCaseSensitive: z.boolean(),
  comboTriggerShortcut: z.string(),
  pickerShortcut: z.string(),
  pasteMethod: pasteMethodSchema,
  theme: themeSchema,
  backupEnabled: z.boolean(),
  backupIntervalHours: z
    .number()
    .int()
    .min(BACKUP_INTERVAL_HOURS.min)
    .max(BACKUP_INTERVAL_HOURS.max),
  maxBackups: z.number().int().min(MAX_BACKUPS.min).max(MAX_BACKUPS.max),
  autoCheckUpdates: z.boolean(),
  excludedApps: z.array(z.string()),
  skippedUpdateVersion: z.string().nullable(),
});

/** Arguments for `refine`: a maximum length in characters, not UTF-16 units. */
const atMost = (label: string, max: number) =>
  [
    (val: string) => val.length <= max || [...val].length <= max,
    { message: `${label} must be at most ${max} characters` },
  ] as const;

/**
 * Create combo schema with validation rules
 * - Keyword is trimmed and must have no whitespace or control characters
 * - Keyword must be at least 2 characters
 * - Snippet cannot be empty or only whitespace
 *
 * The rules and limits are those of the backend, see `validate_keyword` in
 * src-tauri/src/models/combo.rs.
 */
export const createComboSchema = z.object({
  name: z.string().refine(...atMost("Name", 500)),
  description: z.string().refine(...atMost("Description", 10_000)),
  keyword: z
    .string()
    .trim()
    .refine(...atMost("Keyword", 128))
    .refine((val) => [...val].length >= 2, {
      message: "Keyword must be at least 2 characters",
    })
    .refine((val) => !/\s/u.test(val), {
      message: "Keyword cannot contain spaces",
    })
    // Control characters except those that count as whitespace
    .refine((val) => !/[^\P{Cc}\s]/u.test(val), {
      message: "Keyword cannot contain control characters",
    }),
  snippet: z
    .string()
    .refine(...atMost("Snippet", 1_000_000))
    .min(1, "Snippet cannot be empty")
    .refine((val) => val.trim().length > 0, {
      message: "Snippet cannot be only whitespace",
    }),
  groupId: z.guid("Choose a group"),
  matchingMode: matchingModeSchema,
  caseSensitive: z.boolean(),
  enabled: z.boolean(),
});

/**
 * Update combo schema (partial, with same validation rules)
 */
export const updateComboSchema = createComboSchema.partial();

/**
 * Create group schema
 */
export const createGroupSchema = z.object({
  name: z
    .string()
    .trim()
    .min(1, "Group name cannot be empty")
    .refine(...atMost("Group name", 200)),
  description: z.string(),
  enabled: z.boolean(),
});

/**
 * Update group schema (partial)
 */
export const updateGroupSchema = createGroupSchema.partial();

/**
 * What the update check needs of GitHub's answer about a release
 */
export const gitHubReleaseSchema = z.object({
  tag_name: z.string(),
  body: z.string().nullish(),
  published_at: z.string(),
  html_url: z.string(),
  assets: z.array(z.object({ name: z.string(), browser_download_url: z.string() })),
});

/**
 * Inferred TypeScript types from schemas
 */
export type ComboSchema = z.infer<typeof comboSchema>;
export type GroupSchema = z.infer<typeof groupSchema>;
export type ComboLibrarySchema = z.infer<typeof comboLibrarySchema>;
export type PreferencesSchema = z.infer<typeof preferencesSchema>;
export type CreateComboSchema = z.infer<typeof createComboSchema>;
export type UpdateComboSchema = z.infer<typeof updateComboSchema>;
export type CreateGroupSchema = z.infer<typeof createGroupSchema>;
export type UpdateGroupSchema = z.infer<typeof updateGroupSchema>;
