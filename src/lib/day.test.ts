import { describe, expect, it } from "vitest";
import {
  dateToIso,
  draftForDay,
  followToday,
  isoToDate,
  planDayLoad,
  shouldAddThoughtInline,
  shouldReplaceField,
  questionIndex,
} from "./day";

describe("calendar day dates", () => {
  it("round-trips an ISO day through a local Date without timezone drift", () => {
    for (const day of ["2026-12-29", "2026-12-31", "2027-01-01", "2028-02-29"]) {
      expect(dateToIso(isoToDate(day))).toBe(day);
    }
    expect(isoToDate("2026-12-29").getFullYear()).toBe(2026);
    expect(isoToDate("2026-12-29").getMonth()).toBe(11);
    expect(isoToDate("2026-12-29").getDate()).toBe(29);
  });
});

describe("draft day matching", () => {
  it("uses a draft only for the displayed day", () => {
    const draft = { localDay: "2026-12-28", body: "Look up." };
    expect(draftForDay(draft, "2026-12-28")).toEqual(draft);
    expect(draftForDay(draft, "2026-12-29")).toBeNull();
    expect(draftForDay(null, "2026-12-28")).toBeNull();
  });
});

describe("adding a thought", () => {
  it("keeps capture for today and adds inline on any other day", () => {
    expect(shouldAddThoughtInline("2026-12-29", "2026-12-29")).toBe(false);
    expect(shouldAddThoughtInline("2026-12-28", "2026-12-29")).toBe(true);
    expect(shouldAddThoughtInline("2026-12-30", "2026-12-29")).toBe(true);
  });
});

describe("day rollover", () => {
  it("moves to the new today when the window was following today", () => {
    expect(followToday("2026-12-28", "2026-12-28", "2026-12-29")).toBe("2026-12-29");
    expect(followToday(null, "2026-12-28", "2026-12-29")).toBe("2026-12-29");
  });

  it("keeps a browsed historical day across midnight", () => {
    expect(followToday("2026-12-26", "2026-12-28", "2026-12-29")).toBe("2026-12-26");
  });

  it("leaves the selection alone when the date has not changed", () => {
    expect(followToday("2026-12-28", "2026-12-28", "2026-12-28")).toBe("2026-12-28");
  });
});

describe("day navigation", () => {
  const base = {
    loadedDay: "2026-12-29",
    nextDay: "2026-12-29",
    today: "2026-12-29",
    closed: false,
    hasIntention: true,
    mode: "day" as const,
  };

  it("resets dirty fields when the loaded day changes", () => {
    const plan = planDayLoad({ ...base, nextDay: "2026-12-28" });
    expect(plan.dayChanged).toBe(true);
    expect(plan.resetFields).toBe(true);
    expect(shouldReplaceField(plan, true)).toBe(true);
    expect(shouldReplaceField(plan, false)).toBe(true);
  });

  it("keeps dirty fields on a reload of the same day", () => {
    const plan = planDayLoad(base);
    expect(plan.dayChanged).toBe(false);
    expect(shouldReplaceField(plan, true)).toBe(false);
    expect(shouldReplaceField(plan, false)).toBe(true);
  });

  it("treats the first load as no change", () => {
    const plan = planDayLoad({ ...base, loadedDay: null });
    expect(plan.dayChanged).toBe(false);
    expect(plan.resetFields).toBe(false);
  });

  it("leaves review when navigating away from today", () => {
    const plan = planDayLoad({ ...base, mode: "review", nextDay: "2026-12-28" });
    expect(plan.mode).toBe("day");
  });

  it("keeps review on a reload of today", () => {
    expect(planDayLoad({ ...base, mode: "review" }).mode).toBe("review");
  });

  it("drops review when today is closed elsewhere", () => {
    expect(planDayLoad({ ...base, mode: "review", closed: true }).mode).toBe("closed");
  });

  it("shows the morning screen only for an open today without an intention", () => {
    expect(planDayLoad({ ...base, hasIntention: false }).mode).toBe("morning");
    expect(planDayLoad({ ...base, hasIntention: false, nextDay: "2026-12-28", loadedDay: "2026-12-28" }).mode).toBe("day");
  });

  it("leaves review when the day rolls over", () => {
    const plan = planDayLoad({
      ...base,
      mode: "review",
      loadedDay: "2026-12-29",
      nextDay: "2026-12-30",
      today: "2026-12-30",
      hasIntention: false,
    });
    expect(plan.mode).toBe("morning");
    expect(plan.dayChanged).toBe(true);
  });

  it("opens the day, not morning, when the new day has a preset intention", () => {
    const plan = planDayLoad({
      ...base,
      loadedDay: "2026-12-29",
      nextDay: "2026-12-30",
      today: "2026-12-30",
      hasIntention: true,
    });
    expect(plan.mode).toBe("day");
  });
});

describe("questionIndex", () => {
  it("moves one question per day, across months, and wraps", () => {
    const first = questionIndex("2027-01-31", 10);
    expect(questionIndex("2027-02-01", 10)).toBe((first + 1) % 10);
    expect(questionIndex("2027-02-10", 10)).toBe(first);
  });
});
