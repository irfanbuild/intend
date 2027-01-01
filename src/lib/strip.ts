export const STRIP_MIN_WIDTH = 240;
export const STRIP_MAX_WIDTH = 560;
export const STRIP_MAX_WIDTH_LIMIT = 900;
export const STRIP_MASKED_WIDTH = 202;
export const STRIP_HEIGHT_SLIM = 36;
export const STRIP_HEIGHT_REGULAR = 48;
export const STRIP_HEIGHT_ROOMY = 60;
export const STRIP_HEIGHT_MIN = 28;
export const STRIP_HEIGHT_MAX = 80;
export const STRIP_HINT_EXTRA = 48;
/** Design height the mark, text, pen and chrome were drawn for. */
export const STRIP_DESIGN_HEIGHT = 60;
/** Left pad, mark, two gaps, pen, right pad, 2 px card border, 1 px slack. */
export const STRIP_CHROME_WIDTH = 125;
const STRIP_BORDER_WIDTH = 2;
/** Calm hover cue when the sentence already fits and the marquee stays off. */
export const STRIP_HOVER_SHIFT_PX = 3;

export function clampStripHeight(value: number): number {
  if (!Number.isFinite(value)) return STRIP_HEIGHT_REGULAR;
  return Math.min(STRIP_HEIGHT_MAX, Math.max(STRIP_HEIGHT_MIN, Math.round(value)));
}

export function clampStripMaxWidth(value: number): number {
  if (!Number.isFinite(value)) return STRIP_MAX_WIDTH;
  return Math.min(STRIP_MAX_WIDTH_LIMIT, Math.max(STRIP_MIN_WIDTH, Math.round(value)));
}

export function stripScale(height: number): number {
  return clampStripHeight(height) / STRIP_DESIGN_HEIGHT;
}

export function stripTextSize(height: number): number {
  const value = clampStripHeight(height);
  return Math.min(20, Math.max(12, value * 0.36));
}

export function stripMarkSize(height: number): number {
  return Math.max(18, Math.round(28 * stripScale(height)));
}

export function stripPenSize(height: number): number {
  return Math.max(28, Math.round(44 * stripScale(height)));
}

export function stripChromeWidth(height: number): number {
  const scaled = (STRIP_CHROME_WIDTH - STRIP_BORDER_WIDTH) * stripScale(height);
  return Math.ceil(scaled) + STRIP_BORDER_WIDTH + STRIP_HOVER_SHIFT_PX;
}

export function stripMaskedWidth(height: number): number {
  return Math.max(90, Math.round(STRIP_MASKED_WIDTH * stripScale(height)));
}

export function stripMinWidth(maxWidth: number): number {
  return Math.min(STRIP_MIN_WIDTH, clampStripMaxWidth(maxWidth));
}

export function stripWindowHeight(stripHeight: number, showHint: boolean): number {
  const height = clampStripHeight(stripHeight);
  return showHint ? height + STRIP_HINT_EXTRA : height;
}

export function stripHeightPreset(height: number): "slim" | "regular" | "roomy" | "custom" {
  const value = clampStripHeight(height);
  if (value === STRIP_HEIGHT_SLIM) return "slim";
  if (value === STRIP_HEIGHT_REGULAR) return "regular";
  if (value === STRIP_HEIGHT_ROOMY) return "roomy";
  return "custom";
}

export function stripWidthForMeasuredText(
  textWidth: number,
  masked: boolean,
  height: number = STRIP_DESIGN_HEIGHT,
  maxWidth: number = STRIP_MAX_WIDTH,
): number {
  if (masked) return stripMaskedWidth(height);
  const chrome = stripChromeWidth(height);
  const needed = Math.ceil(chrome + Math.max(0, textWidth));
  const max = clampStripMaxWidth(maxWidth);
  return Math.min(max, Math.max(stripMinWidth(max), needed));
}

export function stripTextOverflows(
  textWidth: number,
  masked: boolean,
  height: number = STRIP_DESIGN_HEIGHT,
  maxWidth: number = STRIP_MAX_WIDTH,
): boolean {
  if (masked) return false;
  return stripChromeWidth(height) + textWidth > clampStripMaxWidth(maxWidth);
}

export const MARQUEE_ITERATIONS = 2;

export function marqueeEnabled(overflowing: boolean, hovering: boolean, reducedMotion: boolean): boolean {
  return overflowing && hovering && !reducedMotion;
}

export function pointerOutsideRect(
  clientX: number,
  clientY: number,
  rect: { left: number; right: number; top: number; bottom: number },
): boolean {
  return clientX < rect.left || clientX >= rect.right || clientY < rect.top || clientY >= rect.bottom;
}

/** Cursor and window box are physical pixels from the Tauri window APIs. */
export function cursorOutsideWindow(
  cursor: { x: number; y: number },
  origin: { x: number; y: number },
  size: { width: number; height: number },
): boolean {
  return pointerOutsideRect(cursor.x, cursor.y, {
    left: origin.x,
    right: origin.x + size.width,
    top: origin.y,
    bottom: origin.y + size.height,
  });
}

export function measureSentenceWidth(text: string, font: string): number {
  if (typeof document === "undefined") return text.length * 8.55;
  const canvas = document.createElement("canvas");
  const context = canvas.getContext("2d");
  if (!context) return text.length * 8.55;
  context.font = font;
  return context.measureText(text).width;
}

export function prefersReducedMotion(): boolean {
  return typeof window !== "undefined" && window.matchMedia("(prefers-reduced-motion: reduce)").matches;
}
