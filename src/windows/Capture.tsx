import { useEffect, useRef, useState } from "react";
import { api, onCaptureBlur, onCaptureShown, onChanged, onFlush, type Draft, type Snapshot } from "../api";
import { copy } from "../copy";
import { errorAfterDraftSave, shouldHideCaptureOnFocusEvent, shouldReplaceCaptureBody } from "../lib/capture";
import { captureAction, isComposingKey, trimmed } from "../lib/keys";
import { applyTheme } from "../lib/theme";
import { Mark } from "../Mark";
import "./capture.css";

export function Capture() {
  const [snap, setSnap] = useState<Snapshot | null>(null);
  const [body, setBody] = useState("");
  const [draftId, setDraftId] = useState<string | null>(null);
  const [draftDay, setDraftDay] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const area = useRef<HTMLTextAreaElement>(null);
  const timer = useRef<number | null>(null);
  const generation = useRef(0);
  const dirty = useRef(false);
  const bodyRef = useRef("");
  const draftIdRef = useRef<string | null>(null);
  const draftDayRef = useRef<string | null>(null);
  const savingRef = useRef(false);

  function applyBody(next: string) {
    bodyRef.current = next;
    setBody(next);
  }

  function applyDraft(id: string | null, day: string | null) {
    draftIdRef.current = id;
    draftDayRef.current = day;
    setDraftId(id);
    setDraftDay(day);
  }

  async function refreshSnap() {
    const [next, nextFlags] = await Promise.all([
      api.snapshot(),
      api.flags().catch(() => null),
    ]);
    if (nextFlags) applyTheme(nextFlags.palette, nextFlags.appearance, nextFlags.systemScheme);
    setSnap(next);
    return next;
  }

  async function load(reason: "mount" | "shown") {
    const next = await refreshSnap();
    if (!shouldReplaceCaptureBody(dirty.current, reason)) {
      queueMicrotask(() => area.current?.focus());
      return;
    }
    const draft = next.day.captureDraft;
    if (draft) {
      applyBody(draft.body);
      applyDraft(draft.id, draft.localDay);
    } else {
      applyBody("");
      applyDraft(null, null);
    }
    dirty.current = false;
    queueMicrotask(() => area.current?.focus());
  }

  useEffect(() => {
    void load("mount");
    const unlistenChanged = onChanged(() => void refreshSnap());
    const unlistenShown = onCaptureShown(() => {
      void load("shown");
    });
    const unlistenFlush = onFlush(() => {
      void flushForQuit();
    });
    // The OS took focus away from the window (Rust WindowEvent::Focused(false)).
    const unlistenBlur = onCaptureBlur(() => {
      if (shouldHideCaptureOnFocusEvent("window-focus-lost", { saving: savingRef.current })) {
        void keepAndHide();
      }
    });
    return () => {
      void unlistenChanged.then((fn) => fn());
      void unlistenShown.then((fn) => fn());
      void unlistenFlush.then((fn) => fn());
      void unlistenBlur.then((fn) => fn());
    };
  }, []);

  useEffect(() => {
    const el = area.current;
    if (!el) return;
    el.style.height = "auto";
    const next = Math.max(72, el.scrollHeight);
    el.style.height = `${next}px`;
    const height = Math.min(520, Math.max(238, 166 + next));
    void api.setCaptureSize(636, height);
  }, [body]);

  async function saveDraftWithRetry(
    text: string,
    id: string | null,
    current: () => string = () => bodyRef.current,
  ): Promise<Draft | null> {
    const draft = await api.saveDraft("capture", null, text, id);
    if (draft || !id || !trimmed(text)) return draft;
    // The old draft id was tombstoned; keep the text under a fresh draft.
    applyDraft(null, draftDayRef.current);
    const latest = current();
    if (!trimmed(latest)) return null;
    const resaved = await api.saveDraft("capture", null, latest, null);
    if (resaved) applyDraft(resaved.id, resaved.localDay);
    return resaved;
  }

  function scheduleDraft(next: string, id: string | null) {
    if (timer.current) window.clearTimeout(timer.current);
    const gen = ++generation.current;
    timer.current = window.setTimeout(() => {
      if (gen !== generation.current) return;
      void saveDraftWithRetry(next, id)
        .then((draft) => {
          if (gen !== generation.current) return;
          if (draft) applyDraft(draft.id, draft.localDay);
          else applyDraft(null, draftDayRef.current);
          setError((current) => errorAfterDraftSave(current, true));
        })
        .catch(() => setError(copy.saveFailed));
    }, 300);
  }

  async function flushDraft(next: string) {
    if (timer.current) window.clearTimeout(timer.current);
    generation.current += 1;
    const draft = await saveDraftWithRetry(next, draftIdRef.current);
    if (draft) applyDraft(draft.id, draft.localDay);
    else applyDraft(null, draftDayRef.current);
    return draft;
  }

  async function flushForQuit() {
    try {
      if (trimmed(bodyRef.current)) await flushDraft(bodyRef.current);
    } finally {
      await api.flushAck();
    }
  }

  async function retryDraft() {
    try {
      if (trimmed(bodyRef.current)) await flushDraft(bodyRef.current);
      setError((current) => errorAfterDraftSave(current, true));
    } catch {
      setError(copy.saveFailed);
    }
  }

  async function dismissEmpty() {
    if (timer.current) window.clearTimeout(timer.current);
    generation.current += 1;
    try {
      if (draftIdRef.current) await api.discardDraft("capture", draftIdRef.current);
      applyBody("");
      applyDraft(null, null);
      dirty.current = false;
      setError(null);
      await api.hideCapture();
    } catch {
      setError(copy.saveFailed);
    }
  }

  async function keepAndHide() {
    try {
      if (trimmed(bodyRef.current)) await flushDraft(bodyRef.current);
      else if (draftIdRef.current) await api.discardDraft("capture", draftIdRef.current);
      dirty.current = false;
      setError(null);
      await api.hideCapture();
    } catch {
      setError(copy.saveFailed);
    }
  }

  async function submit() {
    if (savingRef.current) return;
    if (!trimmed(bodyRef.current)) {
      await dismissEmpty();
      return;
    }
    savingRef.current = true;
    setSaving(true);
    setError(null);
    if (timer.current) window.clearTimeout(timer.current);
    generation.current += 1;
    try {
      const text = bodyRef.current;
      let id = draftIdRef.current;
      const draft = await saveDraftWithRetry(text, id, () => text);
      id = draft?.id ?? crypto.randomUUID();
      applyDraft(id, draft?.localDay ?? null);
      await api.commitThought(id, text);
      applyBody("");
      applyDraft(null, null);
      dirty.current = false;
      await api.hideCapture();
    } catch {
      setError(copy.saveFailed);
    } finally {
      savingRef.current = false;
      setSaving(false);
    }
  }

  const intention = snap?.stripIntention;
  const action = captureAction(body);
  const recovered = Boolean(draftId && body);

  return (
    <div className="capture">
      <header>
        <Mark />
        <div className={`intention ${intention && intention.length > 43 ? "small" : ""}`}>
          {intention || copy.takeAMoment}
        </div>
        <button className="icon-btn" aria-label={copy.openDay} onClick={() => void api.openDay()}>
          ↗
        </button>
      </header>
      {recovered && draftDay && snap && draftDay !== snap.today ? (
        <div className="draft-banner">
          <span>{draftDay}</span>
          <button className="btn ghost" onClick={() => void dismissEmpty()}>
            {copy.discard}
          </button>
        </div>
      ) : recovered ? (
        <div className="draft-banner">
          <span>{copy.keepDraft}</span>
          <button className="btn ghost" onClick={() => void dismissEmpty()}>
            {copy.discard}
          </button>
        </div>
      ) : null}
      <textarea
        ref={area}
        value={body}
        placeholder={copy.thoughtPlaceholder}
        aria-label={copy.thoughtPlaceholder}
        onChange={(event) => {
          const next = event.target.value;
          dirty.current = true;
          applyBody(next);
          scheduleDraft(next, draftIdRef.current);
        }}
        onKeyDown={(event) => {
          if (isComposingKey(event)) return;
          if (event.key === "Escape") {
            event.preventDefault();
            void keepAndHide();
            return;
          }
          if (event.key === "Enter" && !event.shiftKey) {
            event.preventDefault();
            void submit();
          }
        }}
      />
      {error ? (
        <p className="save-error">
          {error}{" "}
          <button className="btn ghost" onClick={() => void retryDraft()}>
            {copy.retry}
          </button>
          <button
            className="btn ghost"
            onClick={() => void navigator.clipboard.writeText(body)}
          >
            {copy.copy}
          </button>
        </p>
      ) : null}
      <footer>
        <div className="esc-hint">
          <span className="kbd">{copy.esc}</span>
          {action === "save" ? copy.keepDraft : copy.dismiss}
        </div>
        <button className="btn" onClick={() => void submit()} disabled={saving}>
          {action === "save" ? copy.saveReturn : copy.ret}
        </button>
      </footer>
    </div>
  );
}
