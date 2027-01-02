import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export type Thought = {
  id: string;
  localDay: string;
  capturedMs: number;
  offsetMinutes: number;
  body: string;
  clock: string;
};

export type Draft = {
  surface: string;
  localDay: string;
  id: string;
  startedMs: number;
  offsetMinutes: number;
  body: string;
  updatedMs: number;
};

export type DayView = {
  localDay: string;
  today: string;
  label: string;
  intention: string | null;
  reflection: string | null;
  closed: boolean;
  thoughts: Thought[];
  checkIns: CheckIn[];
  previousDay: string | null;
  nextDay: string | null;
  captureDraft: Draft | null;
  intentionDraft: Draft | null;
  reflectionDraft: Draft | null;
};

export type Snapshot = {
  today: string;
  offsetMinutes: number;
  nowMs: number;
  day: DayView;
  stripIntention: string | null;
  dayClosed: boolean;
  markedDays: string[];
};

export type Flags = {
  hintShown: boolean;
  companionHidden: boolean;
  skippedDay: string | null;
  palette: string;
  appearance: string;
  systemScheme: string;
  masked: boolean;
  keepAbove: boolean;
  launchAtLogin: boolean;
  companionX: number | null;
  companionY: number | null;
  mirrorFolder: string | null;
  stripHeight: number;
  stripMaxWidth: number;
  checkIn: boolean;
  checkInEvery: number;
  quietStart: string;
  quietEnd: string;
};

export type CheckIn = {
  id: string;
  localDay: string;
  atMs: number;
  offsetMinutes: number;
  answer: "held" | "drifted" | "later";
  note: string | null;
  clock: string;
};

export type CheckInEvent = {
  id: string;
  clock: string;
};

export type DesktopStatus = {
  wayland: boolean;
  keepAboveSupported: boolean;
  shortcutBound: string | null;
  captureCommand: string;
  shortcutSetup: "gnome" | "native";
  notesFolder: string | null;
  dataFolder: string | null;
};

let writeChain: Promise<void> = Promise.resolve();

// Tauri runs each async command as its own task. Sending writes one at a time
// per window keeps them in the order the page issued them.
function queueWrite<T>(run: () => Promise<T>): Promise<T> {
  const result = writeChain.then(run, run);
  writeChain = result.then(
    () => undefined,
    () => undefined,
  );
  return result;
}

export const api = {
  snapshot: (day?: string) => invoke<Snapshot>("get_snapshot", { day: day ?? null }),
  day: (day: string) => invoke<DayView>("get_day", { day }),
  saveDraft: (surface: string, localDay: string | null, body: string, id?: string | null) =>
    queueWrite(() => invoke<Draft | null>("save_draft", { surface, localDay, body, id: id ?? null })),
  discardDraft: (surface: string, id?: string | null) =>
    queueWrite(() => invoke<void>("discard_draft", { surface, id: id ?? null })),
  commitThought: (id: string, body: string, day?: string | null) =>
    queueWrite(() => invoke<Thought>("commit_thought", { id, body, day: day ?? null })),
  setIntention: (day: string, intention: string) =>
    queueWrite(() => invoke<DayView>("set_intention", { day, intention })),
  saveReflection: (day: string, reflection: string) =>
    queueWrite(() => invoke<DayView>("save_reflection", { day, reflection })),
  closeDay: (day: string, reflection?: string | null) =>
    queueWrite(() => invoke<DayView>("close_day", { day, reflection: reflection ?? null })),
  reopenDay: (day: string) => queueWrite(() => invoke<DayView>("reopen_day", { day })),
  deleteThought: (id: string) => queueWrite(() => invoke<void>("delete_thought", { id })),
  deleteDay: (day: string) => queueWrite(() => invoke<void>("delete_day", { day })),
  skipMorning: () => queueWrite(() => invoke<void>("skip_morning")),
  openDay: () => invoke<void>("open_day"),
  openCapture: () => invoke<void>("open_capture"),
  hideCapture: () => invoke<void>("hide_capture"),
  hideCompanion: () => invoke<void>("hide_companion"),
  showCompanion: () => invoke<void>("show_companion"),
  hideDay: () => invoke<void>("hide_day"),
  openPreferences: () => invoke<void>("open_preferences"),
  hidePreferences: () => invoke<void>("hide_preferences"),
  desktopStatus: () => invoke<DesktopStatus>("get_desktop_status"),
  setPalette: (palette: string) => invoke<Flags>("set_palette", { palette }),
  setAppearance: (appearance: string) => invoke<Flags>("set_appearance", { appearance }),
  setMasked: (masked: boolean) => invoke<Flags>("set_masked", { masked }),
  setKeepAbove: (keepAbove: boolean) => invoke<Flags>("set_keep_above", { keepAbove }),
  setLaunchAtLogin: (launchAtLogin: boolean) =>
    invoke<Flags>("set_launch_at_login", { launchAtLogin }),
  setupCaptureShortcut: () => invoke<DesktopStatus>("setup_capture_shortcut"),
  quit: () => invoke<void>("quit_app"),
  flushAck: () => invoke<void>("flush_ack"),
  flags: () => invoke<Flags>("get_flags"),
  markHintShown: () => invoke<void>("mark_hint_shown"),
  setCaptureSize: (width: number, height: number) =>
    invoke<void>("set_capture_size", { width, height }),
  setCompanionSize: (width: number, height: number) => invoke<void>("set_companion_size", { width, height }),
  setStripSize: (height: number, maxWidth: number) =>
    invoke<Flags>("set_strip_size", { height, maxWidth }),
  popupCompanionMenu: () => invoke<void>("popup_companion_menu"),
  checkInShown: (id: string) => invoke<void>("check_in_shown", { id }),
  recordCheckIn: (id: string, answer: "held" | "drifted" | "later") =>
    queueWrite(() => invoke<CheckIn>("record_check_in", { id, answer })),
  attachCheckInNote: (id: string, note: string | null) =>
    queueWrite(() => invoke<CheckIn>("attach_check_in_note", { id, note })),
  finishCheckIn: () => invoke<void>("finish_check_in"),
  setCheckIn: (checkIn: boolean) => invoke<Flags>("set_check_in", { checkIn }),
  setCheckInEvery: (every: number) => invoke<Flags>("set_check_in_every", { every }),
  setQuietHours: (start: string, end: string) => invoke<Flags>("set_quiet_hours", { start, end }),
};

export function onChanged(handler: () => void) {
  return listen("intend://changed", handler);
}

export function onCaptureShown(handler: () => void) {
  return listen("intend://capture-shown", handler);
}

export function onCaptureBlur(handler: () => void) {
  return listen("intend://capture-blur", handler);
}

export function onFlush(handler: () => void) {
  return listen("intend://flush", handler);
}

export function onCheckIn(handler: (event: CheckInEvent) => void) {
  return listen<CheckInEvent>("intend://check-in", (event) => handler(event.payload));
}

export function onCheckInEnd(handler: () => void) {
  return listen("intend://check-in-end", handler);
}
