import { describe, it, expect } from "vitest";
import { createComboSchema } from "../schemas";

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
