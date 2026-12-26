import { describe, it, expect } from "vitest";
import { createComboSchema, createGroupSchema, preferencesSchema } from "../schemas";
import { createDefaultPreferences } from "../utils";

const validCombo = {
  name: "Signature",
  description: "",
  keyword: "sig",
  snippet: "Best regards",
  groupId: "3f2b8c1e-9d4a-4f6b-8a2e-1c5d7e9f0a1b",
  matchingMode: "strict",
  caseSensitive: false,
  enabled: true,
};

function errorsFor(overrides: Partial<Record<keyof typeof validCombo, unknown>>): string[] {
  const result = createComboSchema.safeParse({ ...validCombo, ...overrides });
  if (result.success) return [];
  return result.error.issues.map((issue) => `${issue.path.join(".")}: ${issue.message}`);
}

describe("createComboSchema", () => {
  it("accepts a valid combo", () => {
    expect(errorsFor({})).toEqual([]);
  });

  it("rejects a keyword shorter than 2 characters", () => {
    expect(errorsFor({ keyword: "s" })).toEqual(["keyword: Keyword must be at least 2 characters"]);
  });

  it("rejects a keyword containing spaces", () => {
    expect(errorsFor({ keyword: "my sig" })).toEqual(["keyword: Keyword cannot contain spaces"]);
  });

  // The same rules as `validate_keyword` in src-tauri/src/models/combo.rs.
  it("trims the keyword", () => {
    expect(createComboSchema.parse({ ...validCombo, keyword: " sig\t" }).keyword).toBe("sig");
    expect(errorsFor({ keyword: " s " })).toEqual([
      "keyword: Keyword must be at least 2 characters",
    ]);
  });

  it.each(["a\tb", "a\nb", "a\u00a0b", "a\u3000b"])("rejects whitespace in %j", (keyword) => {
    expect(errorsFor({ keyword })).toEqual(["keyword: Keyword cannot contain spaces"]);
  });

  it("rejects control characters", () => {
    expect(errorsFor({ keyword: "a\u0007b" })).toEqual([
      "keyword: Keyword cannot contain control characters",
    ]);
  });

  it("counts characters like the backend", () => {
    expect(errorsFor({ keyword: "😀" })).toEqual([
      "keyword: Keyword must be at least 2 characters",
    ]);
    expect(errorsFor({ keyword: "😀".repeat(128) })).toEqual([]);
  });

  it.each([
    ["keyword", "Keyword", 128],
    ["name", "Name", 500],
    ["description", "Description", 10_000],
    ["snippet", "Snippet", 1_000_000],
  ] as const)("limits the length of the %s", (field, label, max) => {
    expect(errorsFor({ [field]: "x".repeat(max) })).toEqual([]);
    expect(errorsFor({ [field]: "x".repeat(max + 1) })).toEqual([
      `${field}: ${label} must be at most ${max} characters`,
    ]);
  });

  it("rejects an empty snippet", () => {
    expect(errorsFor({ snippet: "" })).toContain("snippet: Snippet cannot be empty");
  });

  it("rejects a whitespace-only snippet", () => {
    expect(errorsFor({ snippet: "   " })).toEqual(["snippet: Snippet cannot be only whitespace"]);
  });

  // The backend gives imported combos without a group the nil UUID, and accepts
  // any 8-4-4-4-12 hex id from imported files, so both must stay editable.
  it.each(["00000000-0000-0000-0000-000000000000", "11111111-1111-1111-1111-111111111111"])(
    "accepts the group id %s",
    (groupId) => {
      expect(errorsFor({ groupId })).toEqual([]);
    },
  );

  it("rejects a group id that is not a UUID", () => {
    expect(errorsFor({ groupId: "not-a-uuid" })).toHaveLength(1);
  });
});

describe("createGroupSchema", () => {
  const parse = (name: string) =>
    createGroupSchema.safeParse({ name, description: "", enabled: true });

  it("trims the name and limits its length", () => {
    expect(parse(" Work ").data?.name).toBe("Work");
    expect(parse("   ").success).toBe(false);
    expect(parse("x".repeat(200)).success).toBe(true);
    expect(parse("x".repeat(201)).success).toBe(false);
  });
});

describe("preferencesSchema", () => {
  // The limits of PreferencesManager::validate in the backend.
  it.each([
    ["backupIntervalHours", 1, 8760],
    ["maxBackups", 1, 1000],
  ] as const)("limits %s like the backend", (field, min, max) => {
    const accepts = (value: number) =>
      preferencesSchema.safeParse({ ...createDefaultPreferences(), [field]: value }).success;
    expect([min - 1, min, max, max + 1, 1.5].map(accepts)).toEqual([
      false,
      true,
      true,
      false,
      false,
    ]);
  });
});
