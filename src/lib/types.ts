// TypeScript types matching Rust models
// These types mirror the Rust data structures in src-tauri/src/models/

/**
 * Matching mode for combo keywords
 * - strict: Match only after word boundaries (spaces, punctuation)
 * - loose: Match anywhere (ends-with matching)
 */
export type MatchingMode = "strict" | "loose";

/**
 * Method for pasting snippets
 * - clipboard: Use system clipboard (faster, more reliable)
 * - simulateKeystrokes: Type out the snippet (for apps that block clipboard)
 * - xdotoolType: Use xdotool type command (best for terminals on Linux)
 */
export type PasteMethod = "clipboard" | "simulateKeystrokes" | "xdotoolType";

/**
 * Application theme
 * - system: Follow system theme
 * - light: Force light theme
 * - dark: Force dark theme
 */
export type Theme = "system" | "light" | "dark";

/**
 * A text snippet combo
 */
export interface Combo {
  /** Unique identifier (UUID v4) */
  id: string;

  /** Display name of the combo */
  name: string;

  /** Optional description */
  description: string;

  /** Trigger keyword (no spaces allowed) */
  keyword: string;

  /** The snippet text to expand (can contain variables) */
  snippet: string;

  /** ID of the group this combo belongs to */
  groupId: string;

  /** Matching mode for the keyword */
  matchingMode: MatchingMode;

  /** Whether keyword matching is case-sensitive */
  caseSensitive: boolean;

  /** Whether this combo is enabled; it only expands if its group is enabled too */
  enabled: boolean;

  /** Number of times this combo has been used */
  useCount: number;

  /** ISO 8601 timestamp of last use (null if never used) */
  lastUsed: string | null;

  /** ISO 8601 timestamp of creation */
  createdAt: string;

  /** ISO 8601 timestamp of last modification */
  modifiedAt: string;
}

/**
 * A group to organize combos
 */
export interface Group {
  /** Unique identifier (UUID v4) */
  id: string;

  /** Display name of the group */
  name: string;

  /** Optional description */
  description: string;

  /** While a group is disabled, none of its combos expand; they keep their own state */
  enabled: boolean;

  /** Whether this is the group for combos without a group; it cannot be deleted */
  isDefault: boolean;

  /** ISO 8601 timestamp of creation */
  createdAt: string;

  /** ISO 8601 timestamp of last modification */
  modifiedAt: string;
}

/**
 * The complete combo library (persisted to combos.json)
 */
export interface ComboLibrary {
  /** Schema version for migration support */
  version: string;

  /** All groups */
  groups: Group[];

  /** All combos */
  combos: Combo[];
}

/**
 * User preferences (persisted to preferences.json)
 */
export interface Preferences {
  /** Whether snippet expansion is enabled globally */
  enabled: boolean;

  /** Play sound on substitution */
  playSound: boolean;

  /** Show icon in system tray */
  showSystemTray: boolean;

  /** Start application on login */
  startAtLogin: boolean;

  /** Start application minimized to tray */
  startMinimized: boolean;

  /** Default matching mode for new combos */
  defaultMatchingMode: MatchingMode;

  /** Default case sensitivity for new combos */
  defaultCaseSensitive: boolean;

  /** Global shortcut to trigger combo manually */
  comboTriggerShortcut: string;

  /** Global shortcut to open combo picker */
  pickerShortcut: string;

  /** Method for pasting snippets */
  pasteMethod: PasteMethod;

  /** Application theme */
  theme: Theme;

  /** Enable automatic backups */
  backupEnabled: boolean;

  /** Interval between automatic backups (in hours) */
  backupIntervalHours: number;

  /** Maximum number of backup files to keep */
  maxBackups: number;

  /** Automatically check for updates */
  autoCheckUpdates: boolean;

  /** List of application names to exclude from expansion */
  excludedApps: string[];

  /** The release that is not reported as an update. Only "skip" and a reset change it. */
  skippedUpdateVersion: string | null;
}

/** A combo that could not be enabled together with others */
export interface RefusedCombo {
  id: string;
  keyword: string;
  reason: string;
}

/**
 * Input for creating a new combo (without id, timestamps, stats)
 */
export type CreateComboInput = Omit<
  Combo,
  "id" | "createdAt" | "modifiedAt" | "useCount" | "lastUsed"
>;

/**
 * Input for updating an existing combo (all fields optional)
 */
export type UpdateComboInput = Partial<
  Omit<Combo, "id" | "createdAt" | "modifiedAt" | "useCount" | "lastUsed">
>;

/**
 * Input for creating a new group (without id, timestamps)
 */
export type CreateGroupInput = Omit<Group, "id" | "isDefault" | "createdAt" | "modifiedAt">;

/**
 * Input for updating an existing group (all fields optional)
 */
export type UpdateGroupInput = Partial<CreateGroupInput>;

// ========================================
// Backup Types
// ========================================

/** Information about a backup file */
export interface BackupInfo {
  id: string;
  timestamp: string;
  sizeBytes: number;
  comboCount: number;
  /** False if the file cannot be read as a backup; it can only be deleted */
  valid: boolean;
}

/** What restoring a backup did */
export interface RestoreResult {
  comboCount: number;
  groupCount: number;
  /** False if the backup has no preferences or they could not be applied */
  preferencesRestored: boolean;
  /** Problems that did not stop the restore */
  warnings: string[];
}

// ========================================
// Import/Export Types
// ========================================

/** Supported import formats */
export type ImportFormat = "beeftextJson" | "beeftextCsv" | "textExpanderCsv" | "muttonTextJson";

/** Supported export formats */
export type ExportFormat = "muttonTextJson" | "textExpanderCsv" | "cheatsheetCsv";

/** How to handle import conflicts */
export type ConflictResolution = "skip" | "overwrite" | "rename";

/** Preview of an import before applying */
export interface ImportPreview {
  format: ImportFormat;
  comboCount: number;
  groupCount: number;
}

/** Result of an import operation */
export interface ImportResult {
  importedCount: number;
  skippedCount: number;
  errors: string[];
}

// ========================================
// Engine Types
// ========================================

/** What the expansion engine is doing */
export interface EngineStatus {
  status: "stopped" | "running" | "paused" | "failed";
  isRunning: boolean;
  isPaused: boolean;
  /** Why the engine does not work, if it has failed */
  reason: string | null;
  /** Whether applications can be excluded on this platform */
  exclusionsSupported: boolean;
}

// ========================================
// Update Types
// ========================================

/** Version information from update check */
export interface VersionInfo {
  version: string;
  releaseUrl: string;
  releaseNotes: string;
  publishedAt: string;
}

/** What to tell the user about the latest release; "skipped" is newer as well */
export type UpdateStatus = "latest" | "available" | "skipped";
