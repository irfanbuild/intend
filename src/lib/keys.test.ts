import { describe, expect, it } from "vitest";
import { captureAction, isComposingKey, trimmed } from "./keys";

describe("capture keys", () => {
  it("treats blank text as Return", () => {
    expect(captureAction("")).toBe("return");
    expect(captureAction("   ")).toBe("return");
    expect(captureAction("Look up")).toBe("save");
  });

  it("does not treat IME composition as a submit", () => {
    expect(isComposingKey({ isComposing: true })).toBe(true);
    expect(isComposingKey({ keyCode: 229 })).toBe(true);
    expect(isComposingKey({ nativeEvent: { isComposing: true } })).toBe(true);
    expect(isComposingKey({ isComposing: false, keyCode: 13 })).toBe(false);
  });

  it("trims unicode whitespace for validation", () => {
    expect(trimmed("  Look up.  ")).toBe("Look up.");
    expect(trimmed("\u00a0")).toBe("");
  });
});
