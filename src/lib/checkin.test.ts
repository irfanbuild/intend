import { describe, expect, it } from "vitest";
import {
  answerFromKey,
  CHECKIN_EXTRA,
  CHECKIN_NOTE_MAX,
  CHECKIN_TIMEOUT_MS,
  checkinWindowHeight,
  isQuietHhmm,
  stillWithItLabel,
  trimmedNote,
} from "./checkin";

describe("check-in labels and keys", () => {
  it("puts the clock on the still-with-it label", () => {
    expect(stillWithItLabel("14:30")).toBe("STILL WITH IT? · 14:30");
    expect(stillWithItLabel("")).toBe("STILL WITH IT?");
  });

  it("maps 1 2 3 to the three answers", () => {
    expect(answerFromKey("1")).toBe("held");
    expect(answerFromKey("2")).toBe("drifted");
    expect(answerFromKey("3")).toBe("later");
    expect(answerFromKey("Enter")).toBeNull();
  });

  it("grows the strip only while a check-in is showing", () => {
    expect(CHECKIN_TIMEOUT_MS).toBe(20_000);
    expect(checkinWindowHeight(48, false, false)).toBe(48);
    expect(checkinWindowHeight(48, true, false)).toBe(96);
    expect(checkinWindowHeight(48, true, true)).toBe(48 + CHECKIN_EXTRA);
  });

  it("trims a one-line drift note", () => {
    expect(trimmedNote("  A message  ")).toBe("A message");
    expect(trimmedNote("   ")).toBe("");
    expect(trimmedNote("one\u2028two\u2029three\u0085four")).toBe("one two three four");
    expect(trimmedNote("a".repeat(240)).length).toBe(CHECKIN_NOTE_MAX);
  });

  it("accepts only complete quiet-hour values", () => {
    expect(isQuietHhmm("19:00")).toBe(true);
    expect(isQuietHhmm("")).toBe(false);
    expect(isQuietHhmm("9:00")).toBe(false);
  });
});
