import { describe, expect, it } from "vitest";
import {
  normalizeAppearance,
  normalizePalette,
  resolveAppearance,
  tokensFor,
  type Palette,
  type ResolvedAppearance,
} from "./theme";

function channel(value: number) {
  const scaled = value / 255;
  return scaled <= 0.04045 ? scaled / 12.92 : ((scaled + 0.055) / 1.055) ** 2.4;
}

function luminance(hex: string) {
  const red = channel(Number.parseInt(hex.slice(1, 3), 16));
  const green = channel(Number.parseInt(hex.slice(3, 5), 16));
  const blue = channel(Number.parseInt(hex.slice(5, 7), 16));
  return 0.2126 * red + 0.7152 * green + 0.0722 * blue;
}

function contrast(a: string, b: string) {
  const first = luminance(a);
  const second = luminance(b);
  const [hi, lo] = first > second ? [first, second] : [second, first];
  return (hi + 0.05) / (lo + 0.05);
}

describe("palette", () => {
  it("defaults unknown values to pale blue", () => {
    expect(normalizePalette("blue")).toBe("blue");
    expect(normalizePalette("mist")).toBe("mist");
    expect(normalizePalette("original")).toBe("original");
    expect(normalizePalette("nope")).toBe("blue");
    expect(normalizePalette(undefined)).toBe("blue");
  });
});

describe("appearance", () => {
  it("defaults unknown values to system", () => {
    expect(normalizeAppearance("system")).toBe("system");
    expect(normalizeAppearance("light")).toBe("light");
    expect(normalizeAppearance("dark")).toBe("dark");
    expect(normalizeAppearance("nope")).toBe("system");
    expect(normalizeAppearance(undefined)).toBe("system");
  });

  it("resolves system from prefers-color-scheme", () => {
    expect(resolveAppearance("system", false)).toBe("light");
    expect(resolveAppearance("system", true)).toBe("dark");
    expect(resolveAppearance("light", true)).toBe("light");
    expect(resolveAppearance("dark", false)).toBe("dark");
    expect(resolveAppearance("nope", true)).toBe("dark");
  });

  it("keeps text contrast at least 4.5:1 on paper and page", () => {
    const palettes: Palette[] = ["blue", "mist", "original"];
    const modes: ResolvedAppearance[] = ["light", "dark"];
    for (const palette of palettes) {
      for (const mode of modes) {
        const tokens = tokensFor(palette, mode);
        expect(contrast(tokens.ink, tokens.paper)).toBeGreaterThanOrEqual(4.5);
        expect(contrast(tokens.ink, tokens.page)).toBeGreaterThanOrEqual(4.5);
        expect(contrast(tokens.muted, tokens.paper)).toBeGreaterThanOrEqual(4.5);
        expect(contrast(tokens.muted, tokens.page)).toBeGreaterThanOrEqual(4.5);
        expect(contrast(tokens.muted, tokens.soft)).toBeGreaterThanOrEqual(4.5);
      }
    }
  });
});
