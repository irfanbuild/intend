import { describe, expect, it } from "vitest";
import { normalizePalette } from "./theme";

describe("palette", () => {
  it("defaults unknown values to pale blue", () => {
    expect(normalizePalette("blue")).toBe("blue");
    expect(normalizePalette("mist")).toBe("mist");
    expect(normalizePalette("original")).toBe("original");
    expect(normalizePalette("nope")).toBe("blue");
    expect(normalizePalette(undefined)).toBe("blue");
  });
});
