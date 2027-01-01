import { describe, expect, it } from "vitest";
import { captureShortcutKeys, isMacPlatform } from "./platform";

describe("platform", () => {
  it("detects macOS from platform or user agent", () => {
    expect(isMacPlatform("MacIntel", "")).toBe(true);
    expect(isMacPlatform("", "Mozilla/5.0 (Macintosh; Intel Mac OS X 14_0)")).toBe(true);
    expect(isMacPlatform("Linux x86_64", "Mozilla/5.0 (X11; Linux x86_64)")).toBe(false);
    expect(isMacPlatform("Win32", "Mozilla/5.0 (Windows NT 10.0)")).toBe(false);
  });

  it("shows Cmd on macOS and Ctrl elsewhere", () => {
    expect(captureShortcutKeys(true)[0]).toContain("Cmd");
    expect(captureShortcutKeys(false)).toEqual(["Ctrl", "Shift", "Space"]);
  });
});
