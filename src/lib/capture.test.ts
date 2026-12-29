import { describe, expect, it } from "vitest";
import { errorAfterDraftSave, shouldHideCaptureOnFocusEvent, shouldReplaceCaptureBody } from "./capture";

describe("capture dirty-field handling", () => {
  it("reloads the field on mount and capture-shown when clean", () => {
    expect(shouldReplaceCaptureBody(false, "mount")).toBe(true);
    expect(shouldReplaceCaptureBody(false, "shown")).toBe(true);
  });

  it("never overwrites a dirty field", () => {
    expect(shouldReplaceCaptureBody(true, "mount")).toBe(false);
    expect(shouldReplaceCaptureBody(true, "shown")).toBe(false);
    expect(shouldReplaceCaptureBody(true, "changed")).toBe(false);
  });

  it("does not reload the body from a change echo", () => {
    expect(shouldReplaceCaptureBody(false, "changed")).toBe(false);
  });
});

describe("capture focus handling", () => {
  it("hides when the window loses OS focus, even with the textarea still active", () => {
    expect(shouldHideCaptureOnFocusEvent("window-focus-lost", { saving: false })).toBe(true);
  });

  it("ignores blurs between elements inside the window", () => {
    expect(shouldHideCaptureOnFocusEvent("element-blur", { saving: false })).toBe(false);
    expect(shouldHideCaptureOnFocusEvent("element-blur", { saving: true })).toBe(false);
  });

  it("leaves a commit in flight to hide the window itself", () => {
    expect(shouldHideCaptureOnFocusEvent("window-focus-lost", { saving: true })).toBe(false);
  });
});

describe("capture save-error banner", () => {
  it("clears after a later successful draft save", () => {
    expect(errorAfterDraftSave("Couldn't save", true)).toBeNull();
  });

  it("stays when the save did not succeed", () => {
    expect(errorAfterDraftSave("Couldn't save", false)).toBe("Couldn't save");
  });
});
