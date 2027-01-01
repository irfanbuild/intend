import { describe, expect, it } from "vitest";
import {
  clampStripHeight,
  clampStripMaxWidth,
  MARQUEE_ITERATIONS,
  marqueeEnabled,
  cursorOutsideWindow,
  pointerOutsideRect,
  STRIP_HOVER_SHIFT_PX,
  STRIP_HEIGHT_MAX,
  STRIP_HEIGHT_MIN,
  STRIP_HEIGHT_REGULAR,
  STRIP_HEIGHT_ROOMY,
  STRIP_HEIGHT_SLIM,
  STRIP_MAX_WIDTH,
  STRIP_MAX_WIDTH_LIMIT,
  STRIP_MIN_WIDTH,
  stripChromeWidth,
  stripHeightPreset,
  stripMarkSize,
  stripMaskedWidth,
  stripPenSize,
  stripTextSize,
  stripTextOverflows,
  stripWidthForMeasuredText,
} from "./strip";

describe("strip size clamps", () => {
  it("keeps height inside 28 to 80 and falls back to Regular", () => {
    expect(clampStripHeight(36)).toBe(STRIP_HEIGHT_SLIM);
    expect(clampStripHeight(48)).toBe(STRIP_HEIGHT_REGULAR);
    expect(clampStripHeight(60)).toBe(STRIP_HEIGHT_ROOMY);
    expect(clampStripHeight(12)).toBe(STRIP_HEIGHT_MIN);
    expect(clampStripHeight(120)).toBe(STRIP_HEIGHT_MAX);
    expect(clampStripHeight(Number.NaN)).toBe(STRIP_HEIGHT_REGULAR);
  });

  it("keeps max width inside 240 to 900", () => {
    expect(clampStripMaxWidth(560)).toBe(STRIP_MAX_WIDTH);
    expect(clampStripMaxWidth(100)).toBe(STRIP_MIN_WIDTH);
    expect(clampStripMaxWidth(1200)).toBe(STRIP_MAX_WIDTH_LIMIT);
  });

  it("names the height presets and treats other values as custom", () => {
    expect(stripHeightPreset(36)).toBe("slim");
    expect(stripHeightPreset(48)).toBe("regular");
    expect(stripHeightPreset(60)).toBe("roomy");
    expect(stripHeightPreset(42)).toBe("custom");
  });
});

describe("strip text and control sizes", () => {
  it("floors text at 12 px and caps it at 20 px", () => {
    expect(stripTextSize(28)).toBe(12);
    expect(stripTextSize(36)).toBeCloseTo(12.96);
    expect(stripTextSize(48)).toBeCloseTo(17.28);
    expect(stripTextSize(60)).toBe(20);
    expect(stripTextSize(80)).toBe(20);
  });

  it("keeps the mark and pen readable at slim heights", () => {
    expect(stripMarkSize(60)).toBe(28);
    expect(stripMarkSize(28)).toBe(18);
    expect(stripPenSize(60)).toBe(44);
    expect(stripPenSize(28)).toBe(28);
  });
});

describe("strip width", () => {
  it("keeps a short sentence at the minimum width", () => {
    expect(stripWidthForMeasuredText(40, false)).toBe(STRIP_MIN_WIDTH);
  });

  it("grows with the measured sentence until the maximum", () => {
    expect(stripWidthForMeasuredText(200, false)).toBe(328);
    expect(stripWidthForMeasuredText(500, false)).toBe(STRIP_MAX_WIDTH);
  });

  it("follows the sentence up to a custom max width", () => {
    expect(stripWidthForMeasuredText(500, false, 60, 400)).toBe(400);
    expect(stripWidthForMeasuredText(200, false, 60, 900)).toBe(328);
    expect(stripWidthForMeasuredText(800, false, 60, 900)).toBe(900);
  });

  it("keeps the masked strip at the compact width", () => {
    expect(stripWidthForMeasuredText(400, true)).toBe(202);
    expect(stripMaskedWidth(60)).toBe(202);
  });

  it("scales chrome with height and keeps the card border", () => {
    expect(STRIP_HOVER_SHIFT_PX).toBe(3);
    expect(stripChromeWidth(60)).toBe(128);
    expect(stripChromeWidth(48)).toBe(104);
    expect(stripChromeWidth(36)).toBe(79);
  });

  it("reserves the hover shift so fitting text does not clip", () => {
    expect(stripChromeWidth(60)).toBe(125 + STRIP_HOVER_SHIFT_PX);
    expect(stripWidthForMeasuredText(200, false)).toBe(128 + 200);
  });
});

describe("strip overflow and marquee", () => {
  it("treats a sentence past the max width as overflow", () => {
    expect(stripTextOverflows(200, false)).toBe(false);
    expect(stripTextOverflows(432, false)).toBe(false);
    expect(stripTextOverflows(433, false)).toBe(true);
    expect(stripTextOverflows(500, false)).toBe(true);
    expect(stripTextOverflows(500, true)).toBe(false);
    expect(stripTextOverflows(300, false, 60, 400)).toBe(true);
  });

  it("plays the marquee at most twice per hover", () => {
    expect(MARQUEE_ITERATIONS).toBe(2);
  });

  it("runs the marquee only on hover when motion is allowed", () => {
    expect(marqueeEnabled(true, true, false)).toBe(true);
    expect(marqueeEnabled(true, false, false)).toBe(false);
    expect(marqueeEnabled(true, true, true)).toBe(false);
    expect(marqueeEnabled(false, true, false)).toBe(false);
  });

  it("keeps a sentence that fits the grown strip from overflowing", () => {
    expect(stripWidthForMeasuredText(200, false)).toBe(328);
    expect(stripTextOverflows(200, false)).toBe(false);
    expect(stripTextOverflows(432, false)).toBe(false);
  });

  it("treats a pointer outside the strip box as not hovering", () => {
    const rect = { left: 10, right: 110, top: 20, bottom: 80 };
    expect(pointerOutsideRect(50, 40, rect)).toBe(false);
    expect(pointerOutsideRect(10, 20, rect)).toBe(false);
    expect(pointerOutsideRect(109, 79, rect)).toBe(false);
    expect(pointerOutsideRect(9, 40, rect)).toBe(true);
    expect(pointerOutsideRect(110, 40, rect)).toBe(true);
    expect(pointerOutsideRect(50, 80, rect)).toBe(true);
    expect(pointerOutsideRect(50, 81, rect)).toBe(true);
  });

  it("treats a physical cursor outside the window box as not hovering", () => {
    const origin = { x: 100, y: 40 };
    const size = { width: 240, height: 60 };
    expect(cursorOutsideWindow({ x: 120, y: 50 }, origin, size)).toBe(false);
    expect(cursorOutsideWindow({ x: 100, y: 40 }, origin, size)).toBe(false);
    expect(cursorOutsideWindow({ x: 340, y: 50 }, origin, size)).toBe(true);
    expect(cursorOutsideWindow({ x: 120, y: 100 }, origin, size)).toBe(true);
    expect(cursorOutsideWindow({ x: 99, y: 50 }, origin, size)).toBe(true);
  });
});
