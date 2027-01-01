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

export function trimmedNote(value: string): string {
  return value.trim();
}
