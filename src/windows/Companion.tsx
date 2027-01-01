import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { api, onChanged, onFlush, type Flags, type Snapshot } from "../api";
import { copy } from "../copy";
import { beginStripPointer, consumeStripClick, markStripDragStarted, pastDragThreshold } from "../lib/drag";
import {
  clampStripHeight,
  clampStripMaxWidth,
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
  stripHoverShiftPx,
  stripScale,
  stripTextOverflows,
  stripTextSize,
  stripWidthForMeasuredText,
  stripWindowHeight,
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
  const suppressClick = useRef({ suppressClick: false });
  const words = useRef<HTMLButtonElement>(null);
  const root = useRef<HTMLDivElement>(null);
  const hoveringRef = useRef(false);
  const lastPointer = useRef<{ x: number; y: number } | null>(null);

  function enterHover() {
    if (hoveringRef.current) return;
    hoveringRef.current = true;
    setHovering(true);
    setMarqueeSpent(false);
  }

  function leaveHover() {
    if (!hoveringRef.current) return;
    hoveringRef.current = false;
    setHovering(false);
  }

  function notePointer(clientX: number, clientY: number) {
    lastPointer.current = { x: clientX, y: clientY };
    const el = root.current;
    if (!el) return;
    if (pointerOutsideRect(clientX, clientY, el.getBoundingClientRect())) leaveHover();
    else enterHover();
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
      window.removeEventListener("focus", onFocus);
      document.removeEventListener("selectstart", blockSelect);
      motion.removeEventListener("change", onMotion);
    };
  }, []);

  useEffect(() => {
    if (!hovering) setMarqueeSpent(false);
  }, [hovering]);

  useEffect(() => {
    const clearHover = () => leaveHover();
    const onVisibility = () => {
      if (document.visibilityState !== "visible") clearHover();
    };
    const onPointerMove = (event: MouseEvent) => {
      notePointer(event.clientX, event.clientY);
    };
    const onBlur = () => {
      const el = root.current;
      const point = lastPointer.current;
      // Keep-above strips stay unfocused. A blur must not wipe hover while the
      // pointer is still over the card; only leave when we know it is outside.
      if (el && point && !pointerOutsideRect(point.x, point.y, el.getBoundingClientRect())) {
        return;
      }
      clearHover();
    };
    window.addEventListener("blur", onBlur);
    document.addEventListener("mouseleave", clearHover);
    document.addEventListener("visibilitychange", onVisibility);
    window.addEventListener("pointermove", onPointerMove);
    window.addEventListener("mousemove", onPointerMove);
    return () => {
      window.removeEventListener("blur", onBlur);
      document.removeEventListener("mouseleave", clearHover);
      document.removeEventListener("visibilitychange", onVisibility);
      window.removeEventListener("pointermove", onPointerMove);
      window.removeEventListener("mousemove", onPointerMove);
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
  const showHint = Boolean(flags && !flags.hintShown && !masked);
  const runMarquee = marqueeEnabled(overflowing, hovering, reducedMotion) && !marqueeSpent;
  const hoverShift = stripHoverShiftPx(overflowing, hovering, reducedMotion);
  const companionClass = ["companion", masked ? "masked" : "", hovering ? "hovering" : ""]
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
    void api.setCompanionSize(width, stripWindowHeight(stripHeight, showHint));
  }, [flags, width, showHint, stripHeight]);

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
      onPointerLeave={() => leaveHover()}
      onMouseEnter={(event) => notePointer(event.clientX, event.clientY)}
      onMouseLeave={() => leaveHover()}
      onMouseMove={(event) => notePointer(event.clientX, event.clientY)}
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
        }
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
                  : hoverShift
                    ? { transform: `translateX(${hoverShift}px)` }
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
      {showHint ? <div className="hint">{copy.hint}</div> : null}
    </div>
  );
}
