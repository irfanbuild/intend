import { describe, expect, it } from "vitest";
import {
  beginStripPointer,
  consumeStripClick,
  markStripDragStarted,
  pastDragThreshold,
  STRIP_DRAG_THRESHOLD_PX,
} from "./drag";

describe("strip drag threshold", () => {
  it("treats a short press as a click", () => {
    expect(STRIP_DRAG_THRESHOLD_PX).toBe(4);
    expect(pastDragThreshold(10, 10, 13, 10)).toBe(false);
    expect(pastDragThreshold(10, 10, 10, 13)).toBe(false);
  });

  it("starts a drag at 4 px", () => {
    expect(pastDragThreshold(10, 10, 14, 10)).toBe(true);
    expect(pastDragThreshold(10, 10, 10, 14)).toBe(true);
    expect(pastDragThreshold(0, 0, 3, 3)).toBe(true);
  });
});

describe("drag then click", () => {
  it("does not swallow the next real click after a drag with no leftover click", () => {
    const guard = { suppressClick: false };
    beginStripPointer(guard);
    markStripDragStarted(guard);
    // The window manager owns the pointer, so no click arrives after the drag.
    beginStripPointer(guard);
    expect(consumeStripClick(guard)).toBe(false);
  });

  it("still swallows a leftover click that belongs to the drag", () => {
    const guard = { suppressClick: false };
    beginStripPointer(guard);
    markStripDragStarted(guard);
    expect(consumeStripClick(guard)).toBe(true);
    expect(consumeStripClick(guard)).toBe(false);
  });
});
