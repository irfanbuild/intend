import { useEffect, useMemo, useRef, useState } from "react";
import { api, onChanged, onFlush, type DayView, type Snapshot, type Thought } from "../api";
import { copy } from "../copy";
import { captureShortcutKeys } from "../lib/platform";
import {
  draftForDay,
  followToday,
  planDayLoad,
  questionIndex,
  shouldAddThoughtInline,
  shouldReplaceField,
  type DayMode,
} from "../lib/day";
import { applyTheme } from "../lib/theme";
import { isComposingKey, trimmed } from "../lib/keys";
import { Mark } from "../Mark";
import { DayPicker } from "../components/DayPicker";
import { ResizeHandles, startHeaderDrag } from "./Chrome";
import "./day.css";

type Mode = DayMode;
type FailedAction =
  | "intention"
  | "reflection"
  | "close"
  | "delete"
  | "draft"
  | "skip"
  | "answer"
  | "reopen"
  | "add";

export function Day() {
  const [snap, setSnap] = useState<Snapshot | null>(null);
  const [view, setView] = useState<DayView | null>(null);
  const [selected, setSelected] = useState<string | null>(null);
  const [mode, setMode] = useState<Mode>("morning");
  const [intention, setIntention] = useState("");
  const [editing, setEditing] = useState(false);
  const [reflection, setReflection] = useState("");
  const [openThought, setOpenThought] = useState<Thought | null>(null);
  const [confirmDelete, setConfirmDelete] = useState(false);
  const [addingThought, setAddingThought] = useState(false);
  const [newThought, setNewThought] = useState("");
  const [answering, setAnswering] = useState(false);
  const [answer, setAnswer] = useState("");
  const [answerSaved, setAnswerSaved] = useState(false);
  const answerRef = useRef("");
  const answerDayRef = useRef("");
  const answerIdRef = useRef<string | null>(null);
  const [menu, setMenu] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [failed, setFailed] = useState<FailedAction | null>(null);
  const draftTimer = useRef<number | null>(null);
  const generation = useRef(0);
  const modeRef = useRef<Mode>("morning");
  const selectedRef = useRef<string | null>(null);
  const todayRef = useRef<string | null>(null);
  const intentionRef = useRef("");
  const reflectionRef = useRef("");
  const intentionDirty = useRef(false);
  const reflectionDirty = useRef(false);
  const intentionDraftIdRef = useRef<string | null>(null);
  const reflectionDraftIdRef = useRef<string | null>(null);
  const viewRef = useRef<DayView | null>(null);
  const switching = useRef(false);
  const newThoughtRef = useRef("");
  const addIdRef = useRef<string | null>(null);
  const addArea = useRef<HTMLTextAreaElement>(null);

  useEffect(() => {
    modeRef.current = mode;
  }, [mode]);
  useEffect(() => {
    selectedRef.current = selected;
  }, [selected]);
  useEffect(() => {
    intentionRef.current = intention;
  }, [intention]);
  useEffect(() => {
    reflectionRef.current = reflection;
  }, [reflection]);
  useEffect(() => {
    viewRef.current = view;
  }, [view]);
  useEffect(() => {
    if (addingThought) addArea.current?.focus();
  }, [addingThought]);

  function cancelDraftTimer() {
    if (draftTimer.current) window.clearTimeout(draftTimer.current);
    draftTimer.current = null;
    generation.current += 1;
  }

  function draftIdRefFor(surface: "intention" | "reflection") {
    return surface === "intention" ? intentionDraftIdRef : reflectionDraftIdRef;
  }

  function draftTextFor(surface: "intention" | "reflection") {
    return surface === "intention" ? intentionRef.current : reflectionRef.current;
  }

  async function saveDraftWithRetry(surface: "intention" | "reflection", day: string, body: string) {
    const idRef = draftIdRefFor(surface);
    const id = idRef.current;
    const draft = await api.saveDraft(surface, day, body, id);
    if (draft) {
      idRef.current = draft.id;
      return draft;
    }
    if (!id || !trimmed(body)) return draft;
    // The old draft id was tombstoned; keep the text under a fresh draft.
    idRef.current = null;
    const latest = draftTextFor(surface);
    if (!trimmed(latest)) return null;
    const resaved = await api.saveDraft(surface, day, latest, null);
    if (resaved) idRef.current = resaved.id;
    return resaved;
  }

  function scheduleDraft(surface: "intention" | "reflection", day: string, body: string) {
    if (draftTimer.current) window.clearTimeout(draftTimer.current);
    const gen = ++generation.current;
    draftTimer.current = window.setTimeout(() => {
      if (gen !== generation.current) return;
      void saveDraftWithRetry(surface, day, body).catch(() => {
        setFailed("draft");
        setError(copy.saveFailed);
      });
    }, 300);
  }

  async function flushDrafts(): Promise<boolean> {
    cancelDraftTimer();
    const current = viewRef.current;
    if (!current) return true;
    try {
      if (intentionDirty.current) {
        await saveDraftWithRetry("intention", current.localDay, intentionRef.current);
      }
      if (reflectionDirty.current) {
        await saveDraftWithRetry("reflection", current.localDay, reflectionRef.current);
      }
      return true;
    } catch {
      setFailed("draft");
      setError(copy.saveFailed);
      return false;
    }
  }

  async function load(day?: string | null) {
    const requested = day ?? selectedRef.current ?? undefined;
    const [next, nextFlags] = await Promise.all([
      api.snapshot(requested),
      api.flags().catch(() => null),
    ]);
    if (nextFlags) applyTheme(nextFlags.palette, nextFlags.appearance, nextFlags.systemScheme);
    const followed = followToday(selectedRef.current, todayRef.current, next.today);
    todayRef.current = next.today;
    const target = day ?? followed ?? requested;
    const loadedDay = viewRef.current?.localDay ?? null;
    const moving = loadedDay !== null && target !== undefined && target !== loadedDay;
    if (moving) {
      // Keep unsaved text as a draft of the day it was typed on before another day replaces it.
      switching.current = true;
      if (!(await saveAnswer()) || !(await flushDrafts())) {
        // Unsaved text could not be kept: stay on this day with the error showing.
        switching.current = false;
        return;
      }
    }
    try {
      const current = target ? await api.day(target) : next.day;
      const plan = planDayLoad({
        loadedDay,
        nextDay: current.localDay,
        today: next.today,
        closed: current.closed,
        hasIntention: Boolean(current.intention),
        mode: modeRef.current,
      });
      if (plan.dayChanged) {
        cancelDraftTimer();
        intentionDirty.current = false;
        reflectionDirty.current = false;
        setEditing(false);
        setOpenThought(null);
        setConfirmDelete(false);
        setAddingThought(false);
        setNewThought("");
        newThoughtRef.current = "";
        addIdRef.current = null;
        setError(null);
        setFailed(null);
      }
      setSnap(next);
      viewRef.current = current;
      setView(current);
      setSelected(current.localDay);
      selectedRef.current = current.localDay;
      modeRef.current = plan.mode;
      setMode(plan.mode);
      const intentionDraft = draftForDay(current.intentionDraft, current.localDay);
      const reflectionDraft = draftForDay(current.reflectionDraft, current.localDay);
      intentionDraftIdRef.current = intentionDraft?.id ?? null;
      reflectionDraftIdRef.current = reflectionDraft?.id ?? null;
      if (plan.resetFields) {
        setAnswering(false);
        setAnswer("");
        setAnswerSaved(false);
        answerRef.current = "";
        answerIdRef.current = null;
      }
      if (shouldReplaceField(plan, intentionDirty.current)) {
        const nextIntention = intentionDraft?.body ?? current.intention ?? "";
        intentionRef.current = nextIntention;
        setIntention(nextIntention);
      }
      if (shouldReplaceField(plan, reflectionDirty.current)) {
        const nextReflection = reflectionDraft?.body ?? current.reflection ?? "";
        reflectionRef.current = nextReflection;
        setReflection(nextReflection);
      }
    } finally {
      switching.current = false;
    }
  }

  useEffect(() => {
    void load();
    const unlisten = onChanged(() => {
      if (!switching.current) void load();
    });
    const unlistenFlush = onFlush(() => {
      // Ack only once the drafts are saved: the window is destroyed on the ack.
      void saveAnswer().then(async (kept) => {
        if (kept && (await flushDrafts())) await api.flushAck();
      });
    });
    const onWindowBlur = () => {
      void flushDrafts();
    };
    const onFocus = () => {
      if (!switching.current) void load();
    };
    window.addEventListener("blur", onWindowBlur);
    window.addEventListener("focus", onFocus);
    return () => {
      void unlisten.then((fn) => fn());
      void unlistenFlush.then((fn) => fn());
      window.removeEventListener("blur", onWindowBlur);
      window.removeEventListener("focus", onFocus);
    };
  }, []);

  // "Later" says nothing about the day, so it is not shown.
  const marks = view?.checkIns.filter((item) => item.answer !== "later") ?? [];
  const isToday = view && snap && view.localDay === snap.today;
  const heading = useMemo(() => {
    if (!view || !snap) return copy.todayIntention;
    if (view.localDay === snap.today) return copy.todayIntention;
    const weekday = view.label.split(",")[0]?.toUpperCase() ?? "";
    return `${weekday}’S INTENTION`;
  }, [view, snap]);

  /** Saves a typed answer as a thought, with its question. False if saving failed. */
  async function saveAnswer() {
    const day = answerDayRef.current;
    if (!day || !trimmed(answerRef.current)) return true;
    const question = copy.questions[questionIndex(day, copy.questions.length)];
    const id = answerIdRef.current ?? (answerIdRef.current = crypto.randomUUID());
    try {
      await api.commitThought(id, `${question}\n${answerRef.current}`, day);
    } catch {
      setFailed("answer");
      setError(copy.saveFailed);
      return false;
    }
    answerRef.current = "";
    answerIdRef.current = null;
    setAnswer("");
    setAnswering(false);
    setAnswerSaved(true);
    setError(null);
    setFailed(null);
    return true;
  }

  async function saveIntention() {
    if (!view || !trimmed(intention)) return;
    // Setting the intention closes this window, so keep a typed answer first.
    if (!(await saveAnswer())) return;
    cancelDraftTimer();
    try {
      await api.setIntention(view.localDay, intention.replace(/\s+/g, " ").trim());
    } catch {
      setFailed("intention");
      setError(copy.saveFailed);
      return;
    }
    intentionDirty.current = false;
    setEditing(false);
    setError(null);
    setFailed(null);
    // The intention is saved; a window or reload hiccup afterwards is not a failed save.
    try {
      if (mode === "morning") await api.hideDay();
      else await load(view.localDay);
    } catch {
      // The next change event reloads the day.
    }
  }

  async function saveReflectionDraftOnly() {
    if (!view) return;
    cancelDraftTimer();
    try {
      await saveDraftWithRetry("reflection", view.localDay, reflection);
      reflectionDirty.current = false;
      setError(null);
      setFailed(null);
      modeRef.current = "day";
      setMode("day");
    } catch {
      setFailed("reflection");
      setError(copy.saveFailed);
    }
  }

  async function closeDay() {
    if (!view) return;
    cancelDraftTimer();
    try {
      await api.closeDay(view.localDay, reflection);
      reflectionDirty.current = false;
      setError(null);
      setFailed(null);
      await load(view.localDay);
    } catch {
      setFailed("close");
      setError(copy.saveFailed);
    }
  }

  function startAddThought() {
    if (!view || !snap) return;
    if (!shouldAddThoughtInline(view.localDay, snap.today)) {
      void api.openCapture();
      return;
    }
    addIdRef.current = crypto.randomUUID();
    newThoughtRef.current = "";
    setNewThought("");
    setAddingThought(true);
    setError(null);
    setFailed(null);
  }

  function cancelAddThought() {
    setAddingThought(false);
    setNewThought("");
    newThoughtRef.current = "";
    addIdRef.current = null;
    if (failed === "add") {
      setFailed(null);
      setError(null);
    }
  }

  async function saveInlineThought() {
    if (!view) return;
    const text = newThoughtRef.current;
    if (!trimmed(text)) return;
    const id = addIdRef.current ?? (addIdRef.current = crypto.randomUUID());
    try {
      await api.commitThought(id, text, view.localDay);
      setAddingThought(false);
      setNewThought("");
      newThoughtRef.current = "";
      addIdRef.current = null;
      setError(null);
      setFailed(null);
      await load(view.localDay);
    } catch {
      setFailed("add");
      setError(copy.saveFailed);
    }
  }

  async function deleteOpenThought() {
    if (!openThought || !view) return;
    try {
      await api.deleteThought(openThought.id);
      setOpenThought(null);
      setError(null);
      setFailed(null);
      await load(view.localDay);
    } catch {
      setFailed("delete");
      setError(copy.saveFailed);
    }
  }

  async function skipMorning() {
    if (!(await saveAnswer())) return;
    try {
      await api.skipMorning();
      setError(null);
      setFailed(null);
    } catch {
      setFailed("skip");
      setError(copy.saveFailed);
    }
  }

  async function reopenToday() {
    if (!view) return;
    try {
      await api.reopenDay(view.localDay);
      setError(null);
      setFailed(null);
      await load(view.localDay);
    } catch {
      setFailed("reopen");
      setError(copy.saveFailed);
    }
  }

  async function retryFailed() {
    if (failed === "draft") await flushDrafts();
    else if (failed === "intention") await saveIntention();
    else if (failed === "reflection") await saveReflectionDraftOnly();
    else if (failed === "close") await closeDay();
    else if (failed === "delete") await deleteOpenThought();
    else if (failed === "skip") await skipMorning();
    else if (failed === "reopen") await reopenToday();
    else if (failed === "add") await saveInlineThought();
    else if (failed === "answer") await saveAnswer();
  }

  function copyFailedText() {
    const text =
      failed === "reflection" || failed === "close"
        ? reflection
        : failed === "delete"
          ? (openThought?.body ?? "")
          : failed === "add"
            ? newThoughtRef.current
            : failed === "answer"
              ? answerRef.current
            : intention;
    void navigator.clipboard.writeText(text);
  }

  if (!view || !snap) {
    return (
      <div className="window-shell">
        <ResizeHandles />
        <div className="day window-card">
          <header className="top" onPointerDown={startHeaderDrag}>
            <div className="brand">
              <Mark small />
              {copy.app}
            </div>
            <button
              className="icon-btn"
              aria-label={copy.closeWindow}
              onClick={() => void api.hideDay()}
            >
              ×
            </button>
          </header>
        </div>
      </div>
    );
  }

  return (
    <div className="window-shell">
      <ResizeHandles />
    <div className="day window-card">
      <header className="top" onPointerDown={startHeaderDrag}>
        <div className="brand">
          <Mark small />
          {copy.app}
        </div>
        <div className="nav">
          <button
            className="icon-btn"
            aria-label={copy.previousDay}
            disabled={!view.previousDay}
            onClick={() => view.previousDay && void load(view.previousDay)}
          >
            ‹
          </button>
          <DayPicker
            value={view.localDay}
            today={snap.today}
            label={view.label}
            markedDays={snap.markedDays}
            onSelect={(day) => void load(day)}
            onToday={() => void load(snap.today)}
          />
          <button
            className="icon-btn"
            aria-label={copy.nextDay}
            disabled={!view.nextDay && view.localDay === snap.today}
            onClick={() => {
              if (view.nextDay) void load(view.nextDay);
              else if (view.localDay !== snap.today) void load(snap.today);
            }}
          >
            ›
          </button>
        </div>
        <button className="icon-btn" aria-label="Menu" onClick={() => setMenu((v) => !v)}>
          ☰
        </button>
        <button
          className="icon-btn"
          aria-label={copy.closeWindow}
          onClick={() => {
            void saveAnswer().then(async (kept) => {
              if (!kept) return;
              await flushDrafts();
              await api.hideDay();
            });
          }}
        >
          ×
        </button>
      </header>
      {menu ? (
        <div className="menu-pop">
          <button onClick={() => { setMenu(false); void api.openCapture(); }}>{copy.pause}</button>
          <button onClick={() => { setMenu(false); void api.hideCompanion(); }}>{copy.hide}</button>
          <button onClick={() => { setMenu(false); void api.openPreferences(); }}>{copy.preferences}</button>
          <button onClick={() => { setMenu(false); void api.quit(); }}>{copy.quit}</button>
        </div>
      ) : null}
      <div className="art" />
      <main className="content">
        {mode === "morning" ? (
          <section className="morning">
            <div className="kicker">{copy.today}</div>
            <h1 className="serif">{copy.morningTitle}</h1>
            <input
              value={intention}
              placeholder={copy.morningHint}
              aria-label={copy.morningTitle}
              onChange={(event) => {
                intentionDirty.current = true;
                setIntention(event.target.value);
                scheduleDraft("intention", view.localDay, event.target.value);
              }}
              onBlur={() => void flushDrafts()}
              onKeyDown={(event) => {
                if (isComposingKey(event)) return;
                if (event.key === "Enter") {
                  event.preventDefault();
                  void saveIntention();
                }
              }}
            />
            <div className="help">
              {copy.morningHelp}
              <span className="guide">{intention.length}/{copy.charGuide}</span>
            </div>
            <div className="question">
              <div className="kicker">{copy.questionKicker}</div>
              <p className="serif">{copy.questions[questionIndex(view.localDay, copy.questions.length)]}</p>
              {answering ? (
                <div className="add-thought">
                  <textarea
                    autoFocus
                    value={answer}
                    placeholder={copy.thoughtPlaceholder}
                    aria-label={copy.questionWrite}
                    onChange={(event) => {
                      answerRef.current = event.target.value;
                      answerDayRef.current = view.localDay;
                      setAnswer(event.target.value);
                    }}
                    onKeyDown={(event) => {
                      if (isComposingKey(event)) return;
                      if (event.key === "Enter" && !event.shiftKey) {
                        event.preventDefault();
                        void saveAnswer();
                      }
                    }}
                  />
                  <div className="add-thought-actions">
                    <button className="btn soft" onClick={() => void saveAnswer()} disabled={!trimmed(answer)}>
                      {copy.save}
                    </button>
                  </div>
                </div>
              ) : (
                <>
                  {answerSaved ? <span className="help">{copy.questionSaved} </span> : null}
                  <button className="btn ghost" onClick={() => setAnswering(true)}>
                    {copy.questionWrite}
                  </button>
                </>
              )}
            </div>
            {error ? (
              <p className="save-error">
                {error}{" "}
                <button className="btn ghost" onClick={() => void retryFailed()}>
                  {copy.retry}
                </button>
                <button className="btn ghost" onClick={() => copyFailedText()}>
                  {copy.copy}
                </button>
              </p>
            ) : null}
            <div className="row-actions">
              <button className="btn ghost" onClick={() => void skipMorning()}>
                {copy.skip}
              </button>
              <button className="btn" onClick={() => void saveIntention()}>
                {copy.setIntention}
              </button>
            </div>
          </section>
        ) : (
          <section>
            <div className="kicker">
              {heading}{" "}
              {!view.closed ? (
                <button className="btn ghost" aria-label={copy.editIntention} onClick={() => setEditing(true)}>
                  ✎
                </button>
              ) : null}
            </div>
            {editing ? (
              <input
                className="edit-line"
                value={intention}
                aria-label={copy.editIntention}
                onChange={(event) => {
                  intentionDirty.current = true;
                  setIntention(event.target.value);
                  scheduleDraft("intention", view.localDay, event.target.value);
                }}
                onBlur={() => void saveIntention()}
                onKeyDown={(event) => {
                  if (isComposingKey(event)) return;
                  if (event.key === "Enter") {
                    event.preventDefault();
                    void saveIntention();
                  }
                }}
              />
            ) : (
              <p className="intention serif">{view.intention || copy.setAnIntention}</p>
            )}
            <div className="section-head">
              <h2>
                {mode === "review" || mode === "closed"
                  ? copy.fromToday
                  : isToday
                    ? copy.thoughts
                    : copy.thoughtsEarlier}
              </h2>
              {mode === "day" && !addingThought ? (
                <button className="btn ghost" onClick={startAddThought}>
                  + {copy.addThought}
                </button>
              ) : null}
            </div>
            {addingThought ? (
              <div className="add-thought">
                <textarea
                  ref={addArea}
                  value={newThought}
                  placeholder={copy.thoughtPlaceholder}
                  aria-label={copy.addThought}
                  onChange={(event) => {
                    newThoughtRef.current = event.target.value;
                    setNewThought(event.target.value);
                  }}
                  onKeyDown={(event) => {
                    if (isComposingKey(event)) return;
                    if (event.key === "Escape") {
                      event.preventDefault();
                      cancelAddThought();
                      return;
                    }
                    if (event.key === "Enter" && !event.shiftKey) {
                      event.preventDefault();
                      void saveInlineThought();
                    }
                  }}
                />
                <div className="add-thought-actions">
                  <button className="btn ghost" onClick={cancelAddThought}>
                    {copy.cancel}
                  </button>
                  <button
                    className="btn"
                    onClick={() => void saveInlineThought()}
                    disabled={!trimmed(newThought)}
                  >
                    {copy.save}
                  </button>
                </div>
              </div>
            ) : null}
            {view.thoughts.length === 0 ? <div className="empty">{copy.emptyThoughts}</div> : null}
            {view.thoughts.map((thought) => (
              <button
                key={thought.id}
                className={thought.clock ? "thought" : "thought no-clock"}
                onClick={() => {
                  setOpenThought(thought);
                  setConfirmDelete(false);
                }}
              >
                {thought.clock ? <time>{thought.clock}</time> : null}
                <span>{thought.body}</span>
              </button>
            ))}
            {marks.length > 0 ? (
              <>
                <div className="section-head">
                  <h2>{copy.checkInsTitle}</h2>
                </div>
                <ul className="marks">
                  {marks.map((item) => {
                    const label = item.answer === "held" ? copy.checkInHeld : copy.checkInDrifted;
                    return (
                      <li key={item.id}>
                        <span className={`dot ${item.answer}`} role="img" aria-label={label} title={label} />
                        {item.clock}
                      </li>
                    );
                  })}
                </ul>
                {marks
                  .filter((item) => item.answer === "drifted" && item.note)
                  .map((item) => (
                    <p key={item.id} className="drift-note">
                      <time>{item.clock}</time>
                      <span>
                        {copy.checkInDrifted} · {item.note}
                      </span>
                    </p>
                  ))}
              </>
            ) : null}
            {mode === "review" || mode === "closed" ? (
              <div style={{ marginTop: 28 }}>
                <h2 className="serif">{copy.stayed}</h2>
                {mode === "closed" ? (
                  <p>{view.reflection}</p>
                ) : (
                  <textarea
                    className="edit-line"
                    value={reflection}
                    placeholder={copy.reflectionHint}
                    aria-label={copy.stayed}
                    onChange={(event) => {
                      reflectionDirty.current = true;
                      setReflection(event.target.value);
                      scheduleDraft("reflection", view.localDay, event.target.value);
                    }}
                    onBlur={() => void flushDrafts()}
                  />
                )}
              </div>
            ) : null}
            {error ? (
              <p className="save-error">
                {error}{" "}
                <button className="btn ghost" onClick={() => void retryFailed()}>
                  {copy.retry}
                </button>
                <button className="btn ghost" onClick={() => copyFailedText()}>
                  {copy.copy}
                </button>
              </p>
            ) : null}
            <div className="footer">
              {mode === "day" ? (
                <>
                  <div>
                    {captureShortcutKeys().map((key) => (
                      <span key={key}>
                        <span className="kbd">{key}</span>{" "}
                      </span>
                    ))}
                    <span className="help">{copy.pause}</span>
                  </div>
                  {isToday && !view.closed ? (
                    <button className="btn soft" onClick={() => { modeRef.current = "review"; setMode("review"); }}>
                      {copy.reviewToday}
                    </button>
                  ) : null}
                </>
              ) : null}
              {mode === "review" ? (
                <>
                  <button className="btn ghost" onClick={() => void saveReflectionDraftOnly()}>
                    {copy.back}
                  </button>
                  <button className="btn" onClick={() => void closeDay()}>
                    {copy.closeDay}
                  </button>
                </>
              ) : null}
              {mode === "closed" ? (
                <>
                  <span className="help">{copy.dayClosed}</span>
                  <span>
                    {!isToday ? (
                      <button className="btn ghost" onClick={() => void load(snap.today)}>
                        {copy.backToToday}
                      </button>
                    ) : null}{" "}
                    <button className="btn ghost" onClick={() => void reopenToday()}>
                      {copy.reopen}
                    </button>
                  </span>
                </>
              ) : null}
            </div>
          </section>
        )}
      </main>
      {openThought ? (
        <div className="dialog" role="dialog" aria-modal="true">
          <div className="card">
            <p>{openThought.body}</p>
            {error ? (
              <p className="save-error">
                {error}{" "}
                <button className="btn ghost" onClick={() => void retryFailed()}>
                  {copy.retry}
                </button>
                <button className="btn ghost" onClick={() => copyFailedText()}>
                  {copy.copy}
                </button>
              </p>
            ) : null}
            <div className="row-actions">
              <button className="btn ghost" onClick={() => setOpenThought(null)}>
                {copy.done}
              </button>
              {!view.closed ? (
                <button
                  className="btn"
                  onClick={() => {
                    if (!confirmDelete) {
                      setConfirmDelete(true);
                      return;
                    }
                    void deleteOpenThought();
                  }}
                >
                  {confirmDelete ? copy.deleteNow : copy.deleteThought}
                </button>
              ) : null}
            </div>
          </div>
        </div>
      ) : null}
    </div>
    </div>
  );
}
