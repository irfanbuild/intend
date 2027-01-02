export const CHECKIN_TIMEOUT_MS = 20_000;
export const CHECKIN_EXTRA = 128;
export const CHECK_IN_EVERY_OPTIONS = [45, 60, 90, 120] as const;

export type CheckInPhase = "ask" | "note";
export type CheckInAnswer = "held" | "drifted" | "later";

export function stillWithItLabel(clock: string): string {
  return clock ? `STILL WITH IT? · ${clock}` : "STILL WITH IT?";
}

export function answerFromKey(key: string): CheckInAnswer | null {
  if (key === "1") return "held";
  if (key === "2") return "drifted";
  if (key === "3") return "later";
  return null;
}

export function checkinWindowHeight(stripHeight: number, showHint: boolean, checkingIn: boolean): number {
  if (checkingIn) return stripHeight + CHECKIN_EXTRA;
  return showHint ? stripHeight + 48 : stripHeight;
}

export const CHECKIN_NOTE_MAX = 200;

export function isQuietHhmm(value: string): boolean {
  return /^\d{2}:\d{2}$/.test(value);
}

export function trimmedNote(value: string): string {
  // Count code points so the cap never splits an emoji into a lone surrogate.
  const clean = Array.from(value)
    .map((ch) => {
      const code = ch.codePointAt(0) ?? 0;
      return code < 0x20 || code === 0x7f || code === 0x85 || code === 0x2028 || code === 0x2029 ? " " : ch;
    })
    .join("")
    .trim();
  return Array.from(clean).slice(0, CHECKIN_NOTE_MAX).join("").trim();
}

export const CHECKIN_PRESETS = [45, 60, 90, 120];

/** Whole minutes from 1 to 480; null when the text isn't a usable number. */
export function parseCheckInMinutes(raw: string): number | null {
  const minutes = Number(raw.trim());
  if (!Number.isInteger(minutes) || minutes < 1) return null;
  return Math.min(minutes, 480);
}
