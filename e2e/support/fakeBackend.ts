// A stand-in for the Rust backend. It takes the place of `window.__TAURI_INTERNALS__`,
// the object that Tauri puts into the window, so everything above it is the real app:
// `@tauri-apps/api`, the wrappers in `src/lib/tauri.ts`, the stores and the components.
//
// It runs in the test and not in the page, so its state survives a reload, and
// everything passes through JSON like in the app.
//
// It follows the rules in `src-tauri/src/managers` only as far as a test needs them. That
// the wrappers match the Rust commands is checked by `contract_tests.rs`; that the calls
// have the arguments which the wrappers promise is checked here.
import type { Page } from "@playwright/test";
import type {
  BackupInfo,
  Combo,
  ConflictResolution,
  EngineStatus,
  Group,
  ImportPreview,
  ImportResult,
  MatchingMode,
  Preferences,
  RefusedCombo,
  RestoreResult,
  UpdateStatus,
  VersionInfo,
} from "../../src/lib/types";
import { defaultPreferences, guid, sampleLibrary } from "./library";

/** What a command rejects with, see `CommandError` in `src-tauri/src/commands/error.rs` */
export interface CommandError {
  code: string;
  message: string;
}

export interface Call {
  command: string;
  args: Record<string, unknown>;
}

export interface Backup {
  id: string;
  timestamp: string;
  sizeBytes: number;
  combos: Combo[];
  groups: Group[];
  /** Null if the backup has none */
  preferences: Preferences | null;
}

type Answer = { value: unknown } | { error: unknown };

declare global {
  interface Window {
    __fakeBackend: (command: string, args: string) => Promise<Answer>;
    __TAURI_INTERNALS__: {
      metadata: unknown;
      transformCallback: () => number;
      invoke: (command: string, args?: unknown) => Promise<unknown>;
    };
  }
}

interface Kinds {
  string: string;
  boolean: boolean;
  "string[]": string[];
  object: object;
}
type Kind = keyof Kinds;
/** A question mark is for an `Option` in Rust. */
type Parameters = Record<string, Kind | `${Kind}?`>;
type Arguments<P extends Parameters> = {
  [K in keyof P]: P[K] extends `${infer T extends Kind}?`
    ? Kinds[T] | undefined
    : P[K] extends Kind
      ? Kinds[P[K]]
      : never;
};

interface Command {
  parameters: Parameters;
  run: (args: Record<string, unknown>) => unknown;
}

const command = <const P extends Parameters>(
  parameters: P,
  run: (args: Arguments<P>) => unknown = () => null,
): Command => ({ parameters, run: (args) => run(args as Arguments<P>) });

const kindOf = (value: unknown) =>
  Array.isArray(value) && value.every((item) => typeof item === "string")
    ? "string[]"
    : typeof value;

/** Tauri ignores an argument that it does not know, so the app would not notice either. */
function checkArguments({ parameters }: Command, args: Record<string, unknown>): string[] {
  const unknown = Object.keys(args).filter((name) => !(name in parameters));
  const wrong = Object.entries(parameters).filter(([name, kind]) =>
    args[name] === undefined || args[name] === null
      ? !kind.endsWith("?")
      : kindOf(args[name]) !== kind.replace("?", ""),
  );
  return [
    ...unknown.map((name) => `has no argument "${name}"`),
    ...wrong.map(([name, kind]) => `needs "${name}" to be ${kind}`),
  ];
}

class Rejection extends Error {
  constructor(readonly error: CommandError) {
    super(error.message);
  }
}

const invalid = (message: string) => new Rejection({ code: "VALIDATION_ERROR", message });

function find<T extends { id: string }>(items: T[], id: string, kind: "Combo" | "Group"): T {
  const item = items.find((candidate) => candidate.id === id);
  if (item) return item;
  const code = `${kind.toUpperCase()}_NOT_FOUND`;
  throw new Rejection({ code, message: `${kind} not found: ${id}` });
}

const withoutUndefined = <T extends object>(object: T) =>
  Object.fromEntries(Object.entries(object).filter(([, value]) => value !== undefined));

export class FakeBackend {
  // The state. A test can change it before the page is opened and at any time later.
  readonly version = "0.6.3";
  groups: Group[];
  combos: Combo[];
  preferences = defaultPreferences();
  /** Newest first */
  backups: Backup[] = [];
  /** Messages from the start of the app; one about a failed engine is added to them */
  startupWarnings: string[] = [];
  engine: EngineStatus = {
    status: "running",
    isRunning: true,
    isPaused: false,
    reason: null,
    exclusionsSupported: true,
  };
  accessibilityGranted = true;

  /** Every call of the page, oldest first */
  readonly calls: Call[] = [];
  private mistakes: string[] = [];
  private readonly failures = new Map<string, unknown>();
  private createdCount = 0;

  constructor() {
    const { groups, combos } = sampleLibrary();
    this.groups = groups;
    this.combos = combos;
  }

  /** Has to be called before the page is opened. */
  async install(page: Page): Promise<void> {
    await page.exposeFunction("__fakeBackend", (name: string, args: string) =>
      this.answer(name, JSON.parse(args)),
    );
    await page.addInitScript(() => {
      window.__TAURI_INTERNALS__ = {
        metadata: {
          currentWindow: { label: "main" },
          currentWebview: { windowLabel: "main", label: "main" },
        },
        // Only `listen` and channels need this, and the app uses neither. Should that
        // change, the call of the unknown command `plugin:event|listen` fails the test.
        transformCallback: () => 0,
        invoke: async (name, args = {}) => {
          const answer = await window.__fakeBackend(name, JSON.stringify(args));
          if ("error" in answer) throw answer.error;
          return answer.value;
        },
      };
    });
  }

  /** The arguments of every call of one command, oldest first */
  callsOf(name: string): Record<string, unknown>[] {
    return this.calls.filter((call) => call.command === name).map((call) => call.args);
  }

  /** Makes a command reject until `recover` is called. */
  fail(name: string, error: unknown): void {
    if (!(name in this.commands)) throw new Error(`The fake backend has no command "${name}"`);
    this.failures.set(name, error);
  }

  recover(name: string): void {
    this.failures.delete(name);
  }

  /** Returns and forgets the calls that the real backend would not understand. */
  takeMistakes(): string[] {
    const mistakes = this.mistakes;
    this.mistakes = [];
    return mistakes;
  }

  private answer(name: string, args: Record<string, unknown>): Answer {
    this.calls.push({ command: name, args });
    const known = Object.hasOwn(this.commands, name) ? this.commands[name] : undefined;
    if (!known) {
      this.mistakes.push(`${name} is not a command of the fake backend`);
      return { error: `Command ${name} not found` };
    }
    const problems = checkArguments(known, args);
    if (problems.length > 0) {
      this.mistakes.push(...problems.map((problem) => `${name} ${problem}`));
      return { error: `invalid args for command \`${name}\`` };
    }
    if (this.failures.has(name)) return { error: this.failures.get(name) };
    try {
      return { value: known.run(args) ?? null };
    } catch (error) {
      if (error instanceof Rejection) return { error: error.error };
      this.mistakes.push(`${name} crashed the fake backend: ${error}`);
      return { error: `${error}` };
    }
  }

  private readonly commands: Record<string, Command> = {
    // Combos
    get_all_combos: command({}, () => this.combos),
    get_combo: command({ id: "string" }, ({ id }) => this.combos.find((c) => c.id === id)),
    get_keyword_warning: command({ keyword: "string" }, ({ keyword }) =>
      /^\S{2,}$/.test(keyword.trim()) && !/^[a-z0-9]+$/i.test(keyword.trim())
        ? "Typing this keyword will not expand it: only the letters a–z and digits are recognised."
        : null,
    ),
    create_combo: command(
      {
        name: "string",
        description: "string",
        keyword: "string",
        snippet: "string",
        groupId: "string",
        matchingMode: "string",
        caseSensitive: "boolean",
        enabled: "boolean",
      },
      (args) => {
        const combo: Combo = {
          ...args,
          ...this.identity(),
          matchingMode: args.matchingMode as MatchingMode,
          useCount: 0,
          lastUsed: null,
        };
        find(this.groups, combo.groupId, "Group");
        this.checkKeywordIsFree(combo);
        this.combos = [...this.combos, combo];
        return combo;
      },
    ),
    update_combo: command(
      {
        id: "string",
        name: "string?",
        description: "string?",
        keyword: "string?",
        snippet: "string?",
        groupId: "string?",
        matchingMode: "string?",
        caseSensitive: "boolean?",
        enabled: "boolean?",
      },
      ({ id, ...changes }) => {
        const combo: Combo = { ...find(this.combos, id, "Combo"), ...withoutUndefined(changes) };
        this.checkKeywordIsFree(combo);
        this.combos = this.combos.map((c) => (c.id === id ? combo : c));
        return combo;
      },
    ),
    delete_combo: command({ id: "string" }, ({ id }) => {
      find(this.combos, id, "Combo");
      this.combos = this.combos.filter((c) => c.id !== id);
    }),
    duplicate_combo: command({ id: "string" }, ({ id }) => {
      const original = find(this.combos, id, "Combo");
      const copy: Combo = {
        ...original,
        ...this.identity(),
        name: `${original.name} (copy)`,
        enabled: false,
        useCount: 0,
        lastUsed: null,
      };
      this.combos = [...this.combos, copy];
      return copy;
    }),
    move_combo_to_group: command(
      { comboId: "string", groupId: "string" },
      ({ comboId, groupId }) => {
        find(this.groups, groupId, "Group");
        find(this.combos, comboId, "Combo").groupId = groupId;
      },
    ),
    toggle_combo: command({ id: "string" }, ({ id }) => {
      const combo = find(this.combos, id, "Combo");
      if (!combo.enabled) this.checkKeywordIsFree({ ...combo, enabled: true });
      combo.enabled = !combo.enabled;
      return combo.enabled;
    }),
    set_combos_enabled: command({ ids: "string[]", enabled: "boolean" }, ({ ids, enabled }) => {
      const refused: RefusedCombo[] = [];
      for (const id of ids) {
        const combo = find(this.combos, id, "Combo");
        const reason = enabled && this.keywordConflict({ ...combo, enabled });
        if (reason) refused.push({ id, keyword: combo.keyword, reason });
        else combo.enabled = enabled;
      }
      return refused;
    }),

    // Groups
    get_all_groups: command({}, () => this.groups),
    create_group: command({ name: "string", description: "string", enabled: "boolean" }, (args) => {
      this.checkGroupName(args.name);
      const group: Group = { ...args, ...this.identity(), isDefault: false };
      this.groups = [...this.groups, group];
      return group;
    }),
    update_group: command(
      { id: "string", name: "string?", description: "string?", enabled: "boolean?" },
      ({ id, ...changes }) => {
        const group: Group = { ...find(this.groups, id, "Group"), ...withoutUndefined(changes) };
        this.checkGroupName(group.name, id);
        this.groups = this.groups.map((g) => (g.id === id ? group : g));
        return group;
      },
    ),
    delete_group: command({ id: "string" }, ({ id }) => {
      const group = find(this.groups, id, "Group");
      const fallback = this.groups.find((g) => g.isDefault);
      if (group.isDefault || !fallback) throw invalid("Cannot delete the default group");
      for (const combo of this.combos.filter((c) => c.groupId === id)) {
        combo.groupId = fallback.id;
        combo.enabled &&= group.enabled;
      }
      this.groups = this.groups.filter((g) => g.id !== id);
    }),
    toggle_group: command({ id: "string" }, ({ id }) => {
      const group = find(this.groups, id, "Group");
      group.enabled = !group.enabled;
      return group.enabled;
    }),
    reorder_groups: command({ ids: "string[]" }, ({ ids }) => {
      if (ids.length !== this.groups.length || new Set(ids).size !== ids.length) {
        throw invalid("The order does not contain every group exactly once");
      }
      this.groups = ids.map((id) => find(this.groups, id, "Group"));
    }),

    // Preferences
    get_preferences: command({}, () => this.preferences),
    update_preferences: command({ preferences: "object" }, ({ preferences }) => {
      const { skippedUpdateVersion } = this.preferences;
      this.preferences = { ...(preferences as Preferences), skippedUpdateVersion };
    }),
    reset_preferences: command({}, () => (this.preferences = defaultPreferences())),

    // Import, export and backups
    preview_import: command({ content: "string" }, ({ content }): ImportPreview => {
      const { combos, groups } = parseImport(content);
      return {
        format: "muttonTextJson",
        comboCount: combos.length,
        groupCount: groups.length,
      };
    }),
    import_combos: command(
      { content: "string", format: "string", conflictResolution: "string" },
      ({ content, conflictResolution }) =>
        this.importCombos(content, conflictResolution as ConflictResolution),
    ),
    export_combos_to_file: command({ format: "string" }, ({ format }) => {
      const extension = format.endsWith("Json") ? "json" : "csv";
      return `/home/alex/Downloads/muttontext-export.${extension}`;
    }),
    list_backups: command({}, () => this.backups.map(describeBackup)),
    create_backup: command({}, () => describeBackup(this.addBackup())),
    restore_backup: command({ backupId: "string" }, ({ backupId }): RestoreResult => {
      const backup = this.findBackup(backupId);
      this.addBackup();
      this.combos = structuredClone(backup.combos);
      this.groups = structuredClone(backup.groups);
      if (backup.preferences) this.preferences = { ...backup.preferences };
      return {
        comboCount: this.combos.length,
        groupCount: this.groups.length,
        preferencesRestored: backup.preferences !== null,
        warnings: [],
      };
    }),
    delete_backup: command({ backupId: "string" }, ({ backupId }) => {
      const backup = this.findBackup(backupId);
      this.backups = this.backups.filter((b) => b !== backup);
    }),

    // Updates
    check_for_updates: command({ latest: "object" }, ({ latest }): UpdateStatus => {
      const { version } = latest as VersionInfo;
      if (version === this.version) return "latest";
      return version === this.preferences.skippedUpdateVersion ? "skipped" : "available";
    }),
    skip_update_version: command({ version: "string" }, ({ version }) => {
      this.preferences.skippedUpdateVersion = version;
    }),

    // Engine
    get_startup_warnings: command({}, () => {
      const { status, reason } = this.engine;
      const problem = `Text expansion does not work: ${reason}.`;
      return status === "failed" ? [...this.startupWarnings, problem] : this.startupWarnings;
    }),
    get_engine_status: command({}, () => this.engine),
    check_accessibility: command({}, () => this.accessibilityGranted),
    request_accessibility: command({}),

    // Tauri itself and its plugins
    "plugin:app|version": command({}, () => this.version),
    "plugin:window|close": command({ label: "string" }),
    "plugin:opener|open_url": command({ url: "string", with: "string?" }),
  };

  /** What the backend adds to a new combo or group */
  private identity() {
    const now = new Date().toISOString();
    return { id: guid("c", ++this.createdCount), createdAt: now, modifiedAt: now };
  }

  private keywordConflict(combo: Combo): string | null {
    const keyword = combo.keyword.toLowerCase();
    const isInUse = (other: Combo) =>
      other.id !== combo.id && other.enabled && other.keyword.toLowerCase() === keyword;
    const other = combo.enabled && this.combos.find(isInUse);
    return other ? `Keyword '${combo.keyword}' is already used by the combo '${other.name}'` : null;
  }

  private checkKeywordIsFree(combo: Combo): void {
    const conflict = this.keywordConflict(combo);
    if (conflict) throw invalid(conflict);
  }

  private checkGroupName(name: string, id?: string): void {
    const isSame = (group: Group) =>
      group.id !== id && group.name.toLowerCase() === name.toLowerCase();
    const other = this.groups.find(isSame);
    if (other) throw invalid(`A group named '${other.name}' already exists`);
  }

  private importCombos(content: string, conflict: ConflictResolution): ImportResult {
    const { combos, groups } = parseImport(content);
    const fallback = this.groups.find((g) => g.isDefault);
    const result: ImportResult = { importedCount: 0, skippedCount: 0, errors: [] };
    for (const group of groups) {
      if (!this.groups.some((g) => g.id === group.id)) this.groups = [...this.groups, group];
    }
    for (const combo of combos) {
      const groupId = this.groups.find((g) => g.id === combo.groupId)?.id ?? fallback?.id ?? "";
      const existing = this.combos.find((c) => c.keyword === combo.keyword);
      if (existing && conflict === "skip") {
        result.skippedCount++;
        continue;
      }
      result.importedCount++;
      if (existing && conflict === "overwrite") {
        const { id } = existing;
        this.combos = this.combos.map((c) => (c.id === id ? { ...combo, id, groupId } : c));
      } else {
        const keyword = existing ? `${combo.keyword}2` : combo.keyword;
        this.combos = [...this.combos, { ...combo, ...this.identity(), groupId, keyword }];
      }
    }
    return result;
  }

  private addBackup(): Backup {
    const now = new Date().toISOString();
    const backup: Backup = {
      id: now.replace(/[-:Z]/g, "").replace(/[T.]/g, "_"),
      timestamp: now,
      sizeBytes: JSON.stringify([this.combos, this.groups, this.preferences]).length,
      combos: structuredClone(this.combos),
      groups: structuredClone(this.groups),
      preferences: { ...this.preferences },
    };
    this.backups = [backup, ...this.backups];
    return backup;
  }

  private findBackup(id: string): Backup {
    const backup = this.backups.find((b) => b.id === id);
    if (backup) return backup;
    throw new Rejection({ code: "BACKUP_NOT_FOUND", message: `Backup not found: ${id}` });
  }
}

/** The backend also sends the path of the file, which the app does not use. */
function describeBackup(backup: Backup): BackupInfo & { path: string } {
  const { id, timestamp, sizeBytes, combos } = backup;
  const path = `/home/alex/.config/muttontext/backups/${id}.btbackup`;
  return { id, timestamp, sizeBytes, comboCount: combos.length, valid: true, path };
}

/** Reads only the format of MuttonText itself. */
function parseImport(content: string): { combos: Combo[]; groups: Group[] } {
  try {
    const { combos, groups } = JSON.parse(content);
    if (Array.isArray(combos) && Array.isArray(groups)) return { combos, groups };
  } catch {
    // Not JSON
  }
  throw new Rejection({ code: "IMPORT_ERROR", message: "Unrecognized import format" });
}
