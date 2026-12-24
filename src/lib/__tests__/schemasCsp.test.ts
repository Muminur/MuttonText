import { describe, it, expect, vi } from "vitest";
import { createGroupSchema } from "../schemas";

// Own file: zod probes for eval support once per process, on the first parse.
describe("schemas under the app CSP", () => {
  it("validates without compiling code from strings", () => {
    const functionConstructor = vi.spyOn(globalThis, "Function");

    const result = createGroupSchema.safeParse({ name: "", description: "", enabled: true });

    expect(result.success).toBe(false);
    expect(functionConstructor).not.toHaveBeenCalled();
    functionConstructor.mockRestore();
  });
});
