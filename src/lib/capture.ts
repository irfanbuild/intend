export function shouldReplaceCaptureBody(dirty: boolean, reason: "mount" | "shown" | "changed"): boolean {
  if (dirty) return false;
  return reason !== "changed";
}

export type CaptureFocusEvent = "window-focus-lost" | "element-blur";

// Only the OS taking focus away from the capture window hides it. Blurs between
// elements inside the window (clicking padding, the buttons, the textarea) never do.
export function shouldHideCaptureOnFocusEvent(
  event: CaptureFocusEvent,
  state: { saving: boolean },
): boolean {
  return event === "window-focus-lost" && !state.saving;
}

// A later successful autosave means the earlier failure no longer applies.
export function errorAfterDraftSave(current: string | null, saved: boolean): string | null {
  return saved ? null : current;
}
