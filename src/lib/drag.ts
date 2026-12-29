export const STRIP_DRAG_THRESHOLD_PX = 4;

export function pastDragThreshold(
  startX: number,
  startY: number,
  x: number,
  y: number,
  threshold = STRIP_DRAG_THRESHOLD_PX,
): boolean {
  const dx = x - startX;
  const dy = y - startY;
  return dx * dx + dy * dy >= threshold * threshold;
}

export type StripClickGuard = { suppressClick: boolean };

export function beginStripPointer(guard: StripClickGuard): void {
  guard.suppressClick = false;
}

export function markStripDragStarted(guard: StripClickGuard): void {
  guard.suppressClick = true;
}

/** True when this click should be ignored because it belongs to a drag. */
export function consumeStripClick(guard: StripClickGuard): boolean {
  if (!guard.suppressClick) return false;
  guard.suppressClick = false;
  return true;
}
