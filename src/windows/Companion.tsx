import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { cursorPosition, getCurrentWindow } from "@tauri-apps/api/window";
import { api, onChanged, onCheckIn, onCheckInEnd, onFlush, type Flags, type Snapshot } from "../api";
import { copy } from "../copy";
import {
  answerFromKey,
  CHECKIN_TIMEOUT_MS,
  checkinWindowHeight,
  stillWithItLabel,
  trimmedNote,
  type CheckInAnswer,
  type CheckInPhase,
} from "../lib/checkin";
import { beginStripPointer, consumeStripClick, markStripDragStarted, pastDragThreshold } from "../lib/drag";
import { isComposingKey } from "../lib/keys";
import {
  clampStripHeight,
  clampStripMaxWidth,
  cursorOutsideWindow,
  MARQUEE_ITERATIONS,
  marqueeEnabled,
  measureSentenceWidth,
  pointerOutsideRect,
  prefersReducedMotion,
  STRIP_HEIGHT_ROOMY,
  STRIP_MAX_WIDTH,
  stripChromeWidth,
  stripMarkSize,
  stripPenSize,
  stripScale,
  stripTextOverflows,
  stripTextSize,
  stripWidthForMeasuredText,
} from "../lib/strip";
import { applyTheme } from "../lib/theme";
import { Mark } from "../Mark";
import "./companion.css";

export function Companion() {
  const [snap, setSnap] = useState<Snapshot | null>(null);
  const [flags, setFlags] = useState<Flags | null>(null);
  const [hovering, setHovering] = useState(false);
  const [marqueeSpent, setMarqueeSpent] = useState(false);
  const [reducedMotion, setReducedMotion] = useState(prefersReducedMotion);
  const [textWidth, setTextWidth] = useState(0);
  const [phase, setPhase] = useState<CheckInPhase | null>(null);
  const [clock, setClock] = useState("");
  const [note, setNote] = useState("");
  const suppressClick = useRef({ suppressClick: false });
  const words = useRef<HTMLButtonElement>(null);
  const root = useRef<HTMLDivElement>(null);
  const noteField = useRef<HTMLInputElement>(null);
  const hoveringRef = useRef(false);
  const lastPointer = useRef<{ x: number; y: number; at: number } | null>(null);
  const phaseRef = useRef<CheckInPhase | null>(null);
  const checkInIdRef = useRef<string | null>(null);
  const noteRef = useRef("");
  const answering = useRef(false);

  function enterHover() {
    if (hoveringRef.current) return;
    hoveringRef.current = true;
    setHovering(true);
    setMarqueeSpent(false);
  }

  function leaveHover() {
    lastPointer.current = null;
    if (!hoveringRef.current) return;
    hoveringRef.current = false;
    setHovering(false);
  }

  function notePointer(clientX: number, clientY: number) {
    lastPointer.current = { x: clientX, y: clientY, at: Date.now() };
    const el = root.current;
    if (!el) return;
    if (pointerOutsideRect(clientX, clientY, el.getBoundingClientRect())) leaveHover();
    else enterHover();
  }

  function recheckHover() {
    const el = root.current;
    const point = lastPointer.current;
    if (!el || !point || pointerOutsideRect(point.x, point.y, el.getBoundingClientRect())) {
      leaveHover();
    }
  }

  function setCheckPhase(next: CheckInPhase | null) {
    phaseRef.current = next;
    setPhase(next);
  }

  async function collapseCheckIn() {
    answering.current = false;
    checkInIdRef.current = null;
    noteRef.current = "";
    setNote("");
    setCheckPhase(null);
    try {
      await api.finishCheckIn();
    } catch {
      // The strip still returns to its normal size on the next flags pass.
    }
  }

  async function answerCheckIn(answer: CheckInAnswer) {
    if (phaseRef.current !== "ask" || answering.current) return;
    const id = checkInIdRef.current;
    if (!id) return;
    answering.current = true;
    try {
      const recorded = await api.recordCheckIn(id, answer);
      checkInIdRef.current = recorded.id;
      if (answer === "drifted") {
        answering.current = false;
        noteRef.current = "";
        setNote("");
        setCheckPhase("note");
        return;
      }
      await collapseCheckIn();
    } catch {
      answering.current = false;
      await collapseCheckIn();
    }
  }

  async function saveNote(skip: boolean) {
    if (phaseRef.current !== "note" || answering.current) return;
    answering.current = true;
    const id = checkInIdRef.current;
    const text = trimmedNote(noteRef.current);
    try {
      if (!skip && id && text) {
        await api.attachCheckInNote(id, text);
      }
      await collapseCheckIn();
    } catch {
      answering.current = false;
    }
  }

  async function endCheckIn() {
    if (phaseRef.current === "note") {
      const id = checkInIdRef.current;
      const text = trimmedNote(noteRef.current);
      if (id && text && !answering.current) {
        answering.current = true;
        try {
          await api.attachCheckInNote(id, text);
        } catch {
          // Collapse even if the note could not be stored.
        }
      }
    }
    await collapseCheckIn();
  }

  async function load() {
    try {
      // Read both before rendering so a masked strip never shows the sentence, even for a frame.
      const [nextSnap, nextFlags] = await Promise.all([api.snapshot(), api.flags()]);
      applyTheme(nextFlags.palette, nextFlags.appearance, nextFlags.systemScheme);
      setFlags(nextFlags);
      setSnap(nextSnap);
    } catch {
      // Keep the last known strip on screen.
    }
  }

  useEffect(() => {
    void load();
    const unlisten = onChanged(() => void load());
    const unlistenFlush = onFlush(() => {
      void api.flushAck();
    });
    const unlistenCheckIn = onCheckIn((event) => {
      answering.current = false;
      checkInIdRef.current = event.id;
      noteRef.current = "";
      setNote("");
      setClock(event.clock);
      setCheckPhase("ask");
      void api.checkInShown(event.id).catch(() => undefined);
    });
    const unlistenCheckInEnd = onCheckInEnd(() => {
      void endCheckIn();
    });
    const onFocus = () => void load();
    const blockSelect = (event: Event) => event.preventDefault();
    const motion = window.matchMedia("(prefers-reduced-motion: reduce)");
    const onMotion = () => setReducedMotion(motion.matches);
    window.addEventListener("focus", onFocus);
    document.addEventListener("selectstart", blockSelect);
    motion.addEventListener("change", onMotion);
    return () => {
      void unlisten.then((fn) => fn());
      void unlistenFlush.then((fn) => fn());
      void unlistenCheckIn.then((fn) => fn());
      void unlistenCheckInEnd.then((fn) => fn());
      window.removeEventListener("focus", onFocus);
      document.removeEventListener("selectstart", blockSelect);
      motion.removeEventListener("change", onMotion);
    };
  }, []);

  useEffect(() => {
    if (!phase) return;
    const timer = window.setTimeout(() => {
      if (phaseRef.current === "ask") void answerCheckIn("later");
      else if (phaseRef.current === "note") void saveNote(true);
    }, CHECKIN_TIMEOUT_MS);
    return () => window.clearTimeout(timer);
  }, [phase, note]);

  useEffect(() => {
    if (phase === "note") noteField.current?.focus();
  }, [phase]);

  useEffect(() => {
    if (!hovering) setMarqueeSpent(false);
  }, [hovering]);

  useEffect(() => {
    if (!hovering) return;
    let cancelled = false;
    const poll = async () => {
      if (cancelled || !hoveringRef.current) return;
      try {
        const win = getCurrentWindow();
        const [cursor, origin, size] = await Promise.all([
          cursorPosition(),
          win.outerPosition(),
          win.outerSize(),
        ]);
        if (cancelled || !hoveringRef.current) return;
        if (cursorOutsideWindow(cursor, origin, size)) leaveHover();
      } catch {
        const point = lastPointer.current;
        if (!point || Date.now() - point.at >= 1500) leaveHover();
      }
    };
    const timer = window.setInterval(() => {
      void poll();
    }, 250);
    return () => {
      cancelled = true;
      window.clearInterval(timer);
    };
  }, [hovering]);

  useEffect(() => {
    const clearHover = () => leaveHover();
    const onVisibility = () => {
      if (document.visibilityState !== "visible") clearHover();
    };
    const onPointerMove = (event: PointerEvent) => {
      notePointer(event.clientX, event.clientY);
    };
    const onBlur = () => {
      const el = root.current;
      const point = lastPointer.current;
      // Keep hover only if a very recent pointer sample was still inside.
      if (
        el &&
        point &&
        Date.now() - point.at <= 100 &&
        !pointerOutsideRect(point.x, point.y, el.getBoundingClientRect())
      ) {
        return;
      }
      clearHover();
    };
    window.addEventListener("blur", onBlur);
    document.addEventListener("mouseleave", clearHover);
    document.addEventListener("visibilitychange", onVisibility);
    window.addEventListener("pointermove", onPointerMove);
    return () => {
      window.removeEventListener("blur", onBlur);
      document.removeEventListener("mouseleave", clearHover);
      document.removeEventListener("visibilitychange", onVisibility);
      window.removeEventListener("pointermove", onPointerMove);
    };
  }, []);

  const masked = flags ? flags.masked : true;
  const title = masked ? copy.app : snap?.stripIntention || copy.setAnIntention;
  const stripHeight = clampStripHeight(flags?.stripHeight ?? STRIP_HEIGHT_ROOMY);
  const stripMaxWidth = clampStripMaxWidth(flags?.stripMaxWidth ?? STRIP_MAX_WIDTH);
  const scale = stripScale(stripHeight);
  const textSize = stripTextSize(stripHeight);
  const markSize = stripMarkSize(stripHeight);
  const penSize = stripPenSize(stripHeight);
  const chrome = stripChromeWidth(stripHeight);
  const width = useMemo(
    () => stripWidthForMeasuredText(textWidth, masked, stripHeight, stripMaxWidth),
    [textWidth, masked, stripHeight, stripMaxWidth],
  );
  const overflowing = stripTextOverflows(textWidth, masked, stripHeight, stripMaxWidth);
  const checkingIn = phase !== null && !masked;
  const showHint = Boolean(flags && !flags.hintShown && !masked && !checkingIn);
  const runMarquee =
    marqueeEnabled(overflowing, hovering, reducedMotion) && !marqueeSpent && !checkingIn;
  const companionClass = [
    "companion",
    masked ? "masked" : "",
    hovering ? "hovering" : "",
    checkingIn ? "checkin" : "",
  ]
    .filter(Boolean)
    .join(" ");

  useLayoutEffect(() => {
    const el = words.current;
    if (!el) return;
    const font = getComputedStyle(el).font;
    setTextWidth(measureSentenceWidth(title, font));
  }, [title, flags, snap, stripHeight, textSize]);

  useEffect(() => {
    if (!flags) return;
    void api.setCompanionSize(width, checkinWindowHeight(stripHeight, showHint, checkingIn)).finally(() => {
      recheckHover();
    });
  }, [flags, width, showHint, stripHeight, checkingIn]);

  useEffect(() => {
    if (!flags || flags.hintShown) return;
    let timer: number | undefined;
    const clear = () => {
      if (timer) window.clearTimeout(timer);
      timer = undefined;
    };
    const arm = () => {
      clear();
      if (document.visibilityState !== "visible") return;
      timer = window.setTimeout(() => {
        void api.markHintShown();
        setFlags({ ...flags, hintShown: true });
      }, 8000);
    };
    arm();
    document.addEventListener("visibilitychange", arm);
    return () => {
      clear();
      document.removeEventListener("visibilitychange", arm);
    };
  }, [flags]);

  function openMenu() {
    void api.popupCompanionMenu().catch(() => undefined);
  }

  function onPointerDown(event: React.PointerEvent<HTMLDivElement>) {
    beginStripPointer(suppressClick.current);
    if (event.button !== 0) return;
    const target = event.target as HTMLElement | null;
    if (target?.closest("button, input")) return;
    const startX = event.screenX;
    const startY = event.screenY;
    const onMove = (move: PointerEvent) => {
      if (!pastDragThreshold(startX, startY, move.screenX, move.screenY)) return;
      cleanup();
      markStripDragStarted(suppressClick.current);
      void getCurrentWindow().startDragging();
    };
    const onUp = () => cleanup();
    const cleanup = () => {
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onUp);
    };
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
  }

  if (!flags || !snap) return <div className="companion" ref={root} />;

  return (
    <div
      ref={root}
      className={companionClass}
      style={{
        ["--strip-height" as string]: `${stripHeight}px`,
        ["--strip-scale" as string]: String(scale),
        ["--strip-text" as string]: `${textSize}px`,
        ["--strip-mark" as string]: `${markSize}px`,
        ["--strip-pen" as string]: `${penSize}px`,
        ["--marquee-iterations" as string]: String(MARQUEE_ITERATIONS),
      }}
      tabIndex={0}
      onPointerDown={onPointerDown}
      onPointerEnter={(event) => notePointer(event.clientX, event.clientY)}
      onPointerMove={(event) => notePointer(event.clientX, event.clientY)}
      onPointerLeave={() => leaveHover()}
      onMouseDown={(event) => {
        if (event.detail > 1) event.preventDefault();
      }}
      onDragStart={(event) => event.preventDefault()}
      onClickCapture={(event) => {
        if (!consumeStripClick(suppressClick.current)) return;
        event.preventDefault();
        event.stopPropagation();
      }}
      onContextMenu={(event) => {
        event.preventDefault();
        openMenu();
      }}
      onKeyDown={(event) => {
        if (event.key === "ContextMenu" || (event.shiftKey && event.key === "F10")) {
          event.preventDefault();
          openMenu();
          return;
        }
        if (phase !== "ask" || isComposingKey(event)) return;
        const answer = answerFromKey(event.key);
        if (!answer) return;
        event.preventDefault();
        void answerCheckIn(answer);
      }}
    >
      <div className="strip">
        <div className="handle" aria-label={copy.app}>
          <Mark />
        </div>
        <button
          ref={words}
          className={["words", overflowing ? "overflow" : "", runMarquee ? "marquee" : ""]
            .filter(Boolean)
            .join(" ")}
          title={overflowing && reducedMotion ? title : undefined}
          onClick={() => void api.openDay()}
          onMouseDown={(event) => {
            if (event.detail > 1) event.preventDefault();
          }}
        >
          <span className="words-clip">
            <span
              className="words-track"
              style={
                overflowing
                  ? { ["--marquee-shift" as string]: `${Math.max(0, Math.ceil(textWidth - (width - chrome)))}px` }
                  : undefined
              }
              onAnimationEnd={() => setMarqueeSpent(true)}
            >
              {title}
            </span>
          </span>
        </button>
        {masked ? null : (
          <button className="pen" aria-label={copy.pause} onClick={() => void api.openCapture()}>
            ✎
          </button>
        )}
      </div>
      {checkingIn && phase === "ask" ? (
        <div className="checkin-panel">
          <div className="checkin-head">
            <span className="checkin-label">{stillWithItLabel(clock)}</span>
            <span
              className={["checkin-ring", reducedMotion ? "still" : ""].filter(Boolean).join(" ")}
              aria-hidden="true"
            />
          </div>
          <p className="checkin-sentence">{snap.stripIntention}</p>
          <div className="checkin-chips">
            <button type="button" onClick={() => void answerCheckIn("held")}>
              [1] {copy.heldIt}
            </button>
            <button type="button" onClick={() => void answerCheckIn("drifted")}>
              [2] {copy.drifted}
            </button>
            <button type="button" onClick={() => void answerCheckIn("later")}>
              [3] {copy.later}
            </button>
          </div>
        </div>
      ) : null}
      {checkingIn && phase === "note" ? (
        <div className="checkin-panel">
          <label className="checkin-label" htmlFor="checkin-note">
            {copy.whatPulledYou}
          </label>
          <input
            id="checkin-note"
            ref={noteField}
            className="checkin-note"
            value={note}
            maxLength={200}
            onChange={(event) => {
              noteRef.current = event.target.value;
              setNote(event.target.value);
            }}
            onKeyDown={(event) => {
              if (isComposingKey(event)) return;
              if (event.key === "Enter") {
                event.preventDefault();
                void saveNote(false);
              } else if (event.key === "Escape") {
                event.preventDefault();
                void saveNote(true);
              }
            }}
          />
        </div>
      ) : null}
      {showHint ? <div className="hint">{copy.hint}</div> : null}
    </div>
  );
}
