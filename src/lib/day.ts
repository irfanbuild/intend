export function isoToDate(iso: string): Date {
  const [year, month, day] = iso.split("-").map(Number);
  return new Date(year, month - 1, day);
}

export function dateToIso(date: Date): string {
  const year = String(date.getFullYear()).padStart(4, "0");
  const month = String(date.getMonth() + 1).padStart(2, "0");
  const day = String(date.getDate()).padStart(2, "0");
  return `${year}-${month}-${day}`;
}

export function shouldAddThoughtInline(day: string, today: string): boolean {
  return day !== today;
}

export function draftForDay<T extends { localDay: string }>(
  draft: T | null | undefined,
  localDay: string,
): T | null {
  if (!draft || draft.localDay !== localDay) return null;
  return draft;
}

export function followToday(
  selected: string | null,
  previousToday: string | null,
  nextToday: string,
): string | null {
  if (!previousToday || previousToday === nextToday) return selected;
  if (selected === null || selected === previousToday) return nextToday;
  return selected;
}

export type DayMode = "morning" | "day" | "review" | "closed";

export type DayLoadPlan = {
  dayChanged: boolean;
  mode: DayMode;
  // True when the text fields must be reloaded from the new day, discarding dirty flags.
  resetFields: boolean;
};

export function planDayLoad(input: {
  loadedDay: string | null;
  nextDay: string;
  today: string;
  closed: boolean;
  hasIntention: boolean;
  mode: DayMode;
}): DayLoadPlan {
  const dayChanged = input.loadedDay !== null && input.loadedDay !== input.nextDay;
  const isToday = input.nextDay === input.today;
  const morning = isToday && !input.hasIntention && !input.closed;
  // Review belongs to today only, and never survives a day switch.
  const keepReview = input.mode === "review" && isToday && !dayChanged && !input.closed;
  let mode: DayMode;
  if (input.closed) mode = "closed";
  else if (keepReview) mode = "review";
  else if (morning) mode = "morning";
  else mode = "day";
  return { dayChanged, mode, resetFields: dayChanged };
}

export function shouldReplaceField(plan: DayLoadPlan, dirty: boolean): boolean {
  return plan.resetFields || !dirty;
}

/** Index of the question for a day: the next one each calendar day, stable within it. */
export function questionIndex(localDay: string, count: number): number {
  const [year, month, day] = localDay.split("-").map(Number);
  const days = Math.floor(Date.UTC(year, month - 1, day) / 86_400_000);
  return ((days % count) + count) % count;
}
