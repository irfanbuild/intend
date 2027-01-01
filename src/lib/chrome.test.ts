/// <reference types="node" />
import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { headerDragAllowed, RESIZE_DIRECTIONS, RESIZE_HANDLES } from "./chrome";

const root = new URL("../../", import.meta.url);
const read = (path: string) => readFileSync(new URL(path, root), "utf8");

describe("window chrome drag", () => {
  it("starts a header drag only for a primary press that missed a control", () => {
    expect(headerDragAllowed(0, false)).toBe(true);
    expect(headerDragAllowed(0, true)).toBe(false);
    expect(headerDragAllowed(2, false)).toBe(false);
  });
});

describe("window chrome resize", () => {
  it("covers every edge and corner", () => {
    expect(RESIZE_DIRECTIONS).toHaveLength(8);
    expect(RESIZE_HANDLES.map((handle) => handle.direction)).toEqual([...RESIZE_DIRECTIONS]);
  });
});

describe("rounded window styles", () => {
  it("keeps strip text unselectable", () => {
    const css = read("src/windows/companion.css");
    expect(css).toMatch(/user-select:\s*none/);
    expect(css).toMatch(/-webkit-user-select:\s*none/);
    const theme = read("src/theme.css");
    expect(theme).toMatch(/html, body \{[\s\S]*user-select:\s*none/);
    expect(theme).toMatch(/input, textarea, \[contenteditable\] \{[\s\S]*user-select:\s*text/);
    expect(theme).toMatch(/img, \.mark \{[\s\S]*-webkit-user-drag:\s*none/);
    expect(css).toMatch(/border-radius:\s*14px/);
    expect(css).toMatch(/clay-bright/);
    expect(css).toMatch(/150ms ease/);
    expect(css).toMatch(/prefers-reduced-motion:\s*reduce/);
    expect(css).toMatch(/strip-marquee/);
    expect(css).toMatch(/animation:\s*strip-marquee 9s ease-in-out var\(--marquee-iterations, 2\);/);
    const companion = read("src/windows/Companion.tsx");
    expect(companion).toMatch(/--marquee-iterations/);
    expect(companion).toMatch(/MARQUEE_ITERATIONS/);
    expect(css).not.toMatch(/strip-marquee[^;]*infinite/);
  });

  it("paints day and preferences as rounded cards", () => {
    const css = read("src/windows/chrome.css");
    expect(css).toMatch(/border-radius:\s*18px/);
    expect(css).toMatch(/background:\s*transparent/);
    expect(css).toMatch(/box-shadow:\s*0 4px 14px color-mix\(in srgb, var\(--ink\) 12%, transparent\)/);
  });
});
