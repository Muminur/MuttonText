import { describe, it, expect } from "vitest";
import { getErrorMessage } from "../errors";

describe("getErrorMessage", () => {
  it("reads the message of a backend error, which is a plain object", () => {
    expect(getErrorMessage({ code: "IMPORT_ERROR", message: "Invalid JSON: EOF" })).toBe(
      "Invalid JSON: EOF",
    );
  });

  it("reads the message of an Error", () => {
    expect(getErrorMessage(new TypeError("boom"))).toBe("boom");
  });

  it("returns strings as they are (Tauri rejects bad arguments with one)", () => {
    expect(getErrorMessage("invalid args `format`")).toBe("invalid args `format`");
  });

  it.each([undefined, null, "", {}, { message: 5 }, { message: "" }, new Error("")])(
    "falls back to a readable text for %o",
    (value) => {
      expect(getErrorMessage(value)).toBe("An unknown error occurred");
    },
  );
});
