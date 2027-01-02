import { useEffect, useRef, useState } from "react";
import { api, onChanged, onFlush, type DesktopStatus, type Flags } from "../api";
import { copy } from "../copy";
import {
  clampStripHeight,
  clampStripMaxWidth,
  STRIP_HEIGHT_MAX,
  STRIP_HEIGHT_MIN,
  STRIP_HEIGHT_REGULAR,
  STRIP_HEIGHT_ROOMY,
  STRIP_HEIGHT_SLIM,
  STRIP_MAX_WIDTH_LIMIT,
  STRIP_MIN_WIDTH,
  stripHeightPreset,
} from "../lib/strip";
import { CHECKIN_PRESETS, isQuietHhmm, parseCheckInMinutes } from "../lib/checkin";
import { APPEARANCES, PALETTES, applyTheme, normalizeAppearance, normalizePalette } from "../lib/theme";
import { Mark } from "../Mark";
import { ResizeHandles, startHeaderDrag } from "./Chrome";
import "./preferences.css";

export function Preferences() {
  const [flags, setFlags] = useState<Flags | null>(null);
  const [status, setStatus] = useState<DesktopStatus | null>(null);
  const [copied, setCopied] = useState(false);
  const [setupError, setSetupError] = useState(false);
  const [customHeight, setCustomHeight] = useState("");
  const [maxWidthDraft, setMaxWidthDraft] = useState("");
  const [customHeightMode, setCustomHeightMode] = useState(false);
  const [quietStartDraft, setQuietStartDraft] = useState("");
  const [quietEndDraft, setQuietEndDraft] = useState("");
  const [everyDraft, setEveryDraft] = useState("");
  const [customEveryMode, setCustomEveryMode] = useState(false);
  const editingEvery = useRef(false);
  const editingHeight = useRef(false);
  const editingWidth = useRef(false);
  const editingQuietStart = useRef(false);
  const editingQuietEnd = useRef(false);
  const savedStrip = useRef({ height: STRIP_HEIGHT_REGULAR, maxWidth: STRIP_MIN_WIDTH });
  const appearanceRef = useRef("system");

  async function load() {
    try {
      const next = await api.flags();
      appearanceRef.current = normalizeAppearance(next.appearance);
      applyTheme(next.palette, next.appearance, next.systemScheme);
      setFlags(next);
      savedStrip.current = {
        height: clampStripHeight(next.stripHeight),
        maxWidth: clampStripMaxWidth(next.stripMaxWidth),
      };
      if (!editingHeight.current) {
        setCustomHeight(String(savedStrip.current.height));
        setCustomHeightMode(stripHeightPreset(next.stripHeight) === "custom");
      }
      if (!editingWidth.current) {
        setMaxWidthDraft(String(savedStrip.current.maxWidth));
      }
      if (!editingEvery.current) {
        setEveryDraft(String(next.checkInEvery));
        setCustomEveryMode(!CHECKIN_PRESETS.includes(next.checkInEvery));
      }
      if (!editingQuietStart.current) {
        setQuietStartDraft(next.quietStart);
      }
      if (!editingQuietEnd.current) {
        setQuietEndDraft(next.quietEnd);
      }
      setStatus(await api.desktopStatus());
    } catch {
      // Keep the last known settings on screen.
    }
  }

  async function saveStripSize(height: number, maxWidth: number) {
    const next = await api.setStripSize(height, maxWidth);
    savedStrip.current = {
      height: clampStripHeight(next.stripHeight),
      maxWidth: clampStripMaxWidth(next.stripMaxWidth),
    };
    setFlags(next);
    return next;
  }

  useEffect(() => {
    void load();
    const unlisten = onChanged(() => void load());
    const unlistenFlush = onFlush(() => {
      void api.flushAck();
    });
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        if (document.activeElement instanceof HTMLElement) {
          document.activeElement.blur();
        }
        void api.hidePreferences().catch(() => undefined);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => {
      void unlisten.then((fn) => fn());
      void unlistenFlush.then((fn) => fn());
      window.removeEventListener("keydown", onKey);
    };
  }, []);

  if (!flags || !status) {
    return (
      <div className="window-shell">
        <ResizeHandles />
        <div className="prefs window-card" />
      </div>
    );
  }

  const palette = normalizePalette(flags.palette);
  const appearance = normalizeAppearance(flags.appearance);
  const bound = status.shortcutBound;
  const nativeShortcut = status.shortcutSetup === "native";

  return (
    <div className="window-shell">
      <ResizeHandles />
    <div className="prefs window-card">
      <header className="prefs-header" onPointerDown={startHeaderDrag}>
        <div className="prefs-brand">
          <Mark small />
          <span>{copy.app}</span>
        </div>
        <button
          className="icon-btn"
          aria-label={copy.closeWindow}
          onClick={() => void api.hidePreferences().catch(() => undefined)}
        >
          ×
        </button>
      </header>
      <div className="prefs-body">
      <h1 className="serif">{copy.preferences}</h1>
      <hr className="hairline" />

      <label className="prefs-row">
        <span>{copy.showCompanion}</span>
        <input
          type="checkbox"
          role="switch"
          checked={!flags.companionHidden}
          onChange={(event) => {
            const show = event.target.checked;
            void (show ? api.showCompanion() : api.hideCompanion())
              .then(load)
              .catch(() => undefined);
          }}
        />
      </label>
      <label className="prefs-row">
        <span>{copy.maskStrip}</span>
        <input
          type="checkbox"
          role="switch"
          checked={flags.masked}
          onChange={(event) => {
            void api.setMasked(event.target.checked).then(load).catch(() => undefined);
          }}
        />
      </label>
      {status.keepAboveSupported ? (
        <label className="prefs-row">
          <span>{copy.keepAbove}</span>
          <input
            type="checkbox"
            role="switch"
            checked={flags.keepAbove}
            onChange={(event) => {
              void api.setKeepAbove(event.target.checked).then(load).catch(() => undefined);
            }}
          />
        </label>
      ) : null}
      <label className="prefs-row">
        <span>{copy.launchAtLogin}</span>
        <input
          type="checkbox"
          role="switch"
          checked={flags.launchAtLogin}
          onChange={(event) => {
            void api.setLaunchAtLogin(event.target.checked).then(load).catch(() => undefined);
          }}
        />
      </label>

      <hr className="hairline" />
      <fieldset className="prefs-palette">
        <legend>{copy.appearance}</legend>
        {APPEARANCES.map((id) => (
          <label key={id} className="prefs-choice">
            <input
              type="radio"
              name="appearance"
              value={id}
              checked={appearance === id}
              onChange={() => {
                appearanceRef.current = id;
                applyTheme(palette, id);
                void api.setAppearance(id).then(load).catch(() => undefined);
              }}
            />
            {id === "system" ? copy.appearanceSystem : id === "light" ? copy.appearanceLight : copy.appearanceDark}
          </label>
        ))}
      </fieldset>

      <fieldset className="prefs-palette">
        <legend>{copy.palette}</legend>
        {PALETTES.map((item) => (
          <label key={item.id} className="prefs-choice">
            <input
              type="radio"
              name="palette"
              value={item.id}
              checked={palette === item.id}
              onChange={() => {
                applyTheme(item.id, appearanceRef.current);
                void api.setPalette(item.id).then(load).catch(() => undefined);
              }}
            />
            {item.id === "blue" ? copy.paleBlue : item.id === "mist" ? copy.mistGrey : copy.originalSage}
          </label>
        ))}
      </fieldset>


      <hr className="hairline" />
      <fieldset className="prefs-palette">
        <legend>{copy.checkIn}</legend>
        <label className="prefs-row">
          <span>{copy.checkIn}</span>
          <input
            type="checkbox"
            role="switch"
            checked={flags.checkIn}
            onChange={(event) => {
              void api.setCheckIn(event.target.checked).then(load).catch(() => undefined);
            }}
          />
        </label>
        <label className="prefs-row">
          <span>{copy.checkInEvery}</span>
          <select
            className="prefs-select"
            value={customEveryMode ? "custom" : flags.checkInEvery}
            onChange={(event) => {
              const custom = event.target.value === "custom";
              setCustomEveryMode(custom);
              // Hold Custom open: a reload before the field is focused would close it.
              editingEvery.current = custom;
              if (custom) return;
              setEveryDraft(event.target.value);
              void api.setCheckInEvery(Number(event.target.value)).then(load).catch(() => undefined);
            }}
          >
            {CHECKIN_PRESETS.map((minutes) => (
              <option key={minutes} value={minutes}>
                {minutes} {copy.checkInEveryMin}
              </option>
            ))}
            <option value="custom">{copy.checkInCustom}</option>
          </select>
        </label>
        {customEveryMode ? (
          <label className="prefs-row">
            <span>{copy.checkInMinutes}</span>
            <input
              className="prefs-number"
              type="number"
              min={1}
              max={480}
              value={everyDraft}
              onFocus={() => {
                editingEvery.current = true;
              }}
              onChange={(event) => setEveryDraft(event.target.value)}
              onKeyDown={(event) => {
                if (event.key === "Enter") event.currentTarget.blur();
              }}
              onBlur={() => {
                editingEvery.current = false;
                const minutes = parseCheckInMinutes(everyDraft);
                if (minutes === null || minutes === flags.checkInEvery) {
                  setEveryDraft(String(flags.checkInEvery));
                  return;
                }
                void api.setCheckInEvery(minutes).then(load).catch(() => undefined);
              }}
            />
          </label>
        ) : null}
        <label className="prefs-row">
          <span>{copy.quietStart}</span>
          <input
            className="prefs-time"
            type="time"
            value={quietStartDraft}
            onFocus={() => {
              editingQuietStart.current = true;
            }}
            onChange={(event) => {
              const raw = event.target.value;
              setQuietStartDraft(raw);
              if (!isQuietHhmm(raw)) return;
              const end = isQuietHhmm(quietEndDraft) ? quietEndDraft : flags.quietEnd;
              void api.setQuietHours(raw, end).then(load).catch(() => undefined);
            }}
            onBlur={() => {
              const start = isQuietHhmm(quietStartDraft) ? quietStartDraft : flags.quietStart;
              const end = isQuietHhmm(quietEndDraft) ? quietEndDraft : flags.quietEnd;
              setQuietStartDraft(start);
              void api
                .setQuietHours(start, end)
                .then(load)
                .catch(() => undefined)
                .finally(() => {
                  editingQuietStart.current = false;
                });
            }}
          />
        </label>
        <label className="prefs-row">
          <span>{copy.quietEnd}</span>
          <input
            className="prefs-time"
            type="time"
            value={quietEndDraft}
            onFocus={() => {
              editingQuietEnd.current = true;
            }}
            onChange={(event) => {
              const raw = event.target.value;
              setQuietEndDraft(raw);
              if (!isQuietHhmm(raw)) return;
              const start = isQuietHhmm(quietStartDraft) ? quietStartDraft : flags.quietStart;
              void api.setQuietHours(start, raw).then(load).catch(() => undefined);
            }}
            onBlur={() => {
              const start = isQuietHhmm(quietStartDraft) ? quietStartDraft : flags.quietStart;
              const end = isQuietHhmm(quietEndDraft) ? quietEndDraft : flags.quietEnd;
              setQuietEndDraft(end);
              void api
                .setQuietHours(start, end)
                .then(load)
                .catch(() => undefined)
                .finally(() => {
                  editingQuietEnd.current = false;
                });
            }}
          />
        </label>
        {quietStartDraft === quietEndDraft && isQuietHhmm(quietStartDraft) ? (
          <p className="help">{copy.noQuietHours}</p>
        ) : null}
      </fieldset>

      <hr className="hairline" />
      <fieldset className="prefs-palette">
        <legend>{copy.stripSize}</legend>
        <p className="prefs-sub">{copy.stripHeight}</p>
        {(
          [
            ["slim", copy.stripSlim, STRIP_HEIGHT_SLIM],
            ["regular", copy.stripRegular, STRIP_HEIGHT_REGULAR],
            ["roomy", copy.stripRoomy, STRIP_HEIGHT_ROOMY],
            ["custom", copy.stripCustom, null],
          ] as const
        ).map(([id, label, value]) => (
          <label key={id} className="prefs-choice">
            <input
              type="radio"
              name="strip-height"
              value={id}
              checked={id === "custom" ? customHeightMode : !customHeightMode && stripHeightPreset(flags.stripHeight) === id}
              onChange={() => {
                if (id === "custom") {
                  setCustomHeightMode(true);
                  setCustomHeight(String(clampStripHeight(flags.stripHeight)));
                  return;
                }
                const nextHeight = value ?? STRIP_HEIGHT_REGULAR;
                setCustomHeightMode(false);
                setCustomHeight(String(nextHeight));
                void saveStripSize(nextHeight, savedStrip.current.maxWidth)
                  .then(load)
                  .catch(() => undefined);
              }}
            />
            {label}
          </label>
        ))}
        {customHeightMode ? (
          <label className="prefs-row">
            <span>{copy.stripCustom}</span>
            <input
              className="prefs-number"
              type="number"
              min={STRIP_HEIGHT_MIN}
              max={STRIP_HEIGHT_MAX}
              value={customHeight}
              onFocus={() => {
                editingHeight.current = true;
              }}
              onChange={(event) => {
                const raw = event.target.value;
                setCustomHeight(raw);
                const parsed = Number(raw);
                if (raw.trim() === "" || !Number.isFinite(parsed)) return;
                if (parsed < STRIP_HEIGHT_MIN || parsed > STRIP_HEIGHT_MAX) return;
                void saveStripSize(parsed, savedStrip.current.maxWidth).catch(() => undefined);
              }}
              onBlur={() => {
                const parsed = Number(customHeight);
                if (customHeight.trim() === "" || !Number.isFinite(parsed)) {
                  setCustomHeight(String(savedStrip.current.height));
                  editingHeight.current = false;
                  return;
                }
                const nextHeight = clampStripHeight(parsed);
                setCustomHeight(String(nextHeight));
                void saveStripSize(nextHeight, savedStrip.current.maxWidth)
                  .then(load)
                  .catch(() => undefined)
                  .finally(() => {
                    editingHeight.current = false;
                  });
              }}
            />
          </label>
        ) : null}
        <label className="prefs-row">
          <span>{copy.stripMaxWidth}</span>
          <input
            className="prefs-number"
            type="number"
            min={STRIP_MIN_WIDTH}
            max={STRIP_MAX_WIDTH_LIMIT}
            value={maxWidthDraft}
            onFocus={() => {
              editingWidth.current = true;
            }}
            onChange={(event) => {
              const raw = event.target.value;
              setMaxWidthDraft(raw);
              const parsed = Number(raw);
              if (raw.trim() === "" || !Number.isFinite(parsed)) return;
              if (parsed < STRIP_MIN_WIDTH || parsed > STRIP_MAX_WIDTH_LIMIT) return;
              void saveStripSize(savedStrip.current.height, parsed).catch(() => undefined);
            }}
            onBlur={() => {
              const parsed = Number(maxWidthDraft);
              if (maxWidthDraft.trim() === "" || !Number.isFinite(parsed)) {
                setMaxWidthDraft(String(savedStrip.current.maxWidth));
                editingWidth.current = false;
                return;
              }
              const nextWidth = clampStripMaxWidth(parsed);
              setMaxWidthDraft(String(nextWidth));
              void saveStripSize(savedStrip.current.height, nextWidth)
                .then(load)
                .catch(() => undefined)
                .finally(() => {
                  editingWidth.current = false;
                });
            }}
          />
        </label>
      </fieldset>

      <hr className="hairline" />
      <div className="prefs-shortcut">
        <div className="prefs-row">
          <span>{copy.pause}</span>
          {bound ? (
            <span className="keys">
              {bound.split("+").map((part) => (
                <span className="kbd" key={part}>
                  {part}
                </span>
              ))}
            </span>
          ) : null}
        </div>
        {bound || nativeShortcut ? null : <p className="help">{copy.shortcutFallback}</p>}
        {nativeShortcut && !bound ? <p className="help">{copy.shortcutNativeFallback}</p> : null}
        {bound || nativeShortcut ? null : (
          <button
            className="btn"
            onClick={() => {
              setSetupError(false);
              void api.setupCaptureShortcut()
                .then((next) => {
                  setStatus(next);
                })
                .catch(() => setSetupError(true));
            }}
          >
            {copy.setupShortcut}
          </button>
        )}
        {setupError ? <p className="help">{copy.shortcutFallback}</p> : null}
        <div className="prefs-command">
          <code>{status.captureCommand || copy.captureCommand}</code>
          <button
            className="btn ghost"
            onClick={() => {
              void navigator.clipboard
                .writeText(status.captureCommand || copy.captureCommand)
                .then(() => {
                  setCopied(true);
                })
                .catch(() => undefined);
            }}
          >
            {copy.copy}
          </button>
        </div>
        {copied ? <p className="help">{copy.copy}</p> : null}
      </div>

      <hr className="hairline" />
      <p className="help">{copy.storedLocally}</p>
      {[
        [copy.notesFolder, status.notesFolder],
        [copy.dataFolder, status.dataFolder],
      ].map(([label, path]) =>
        path ? (
          <p key={label} className="help prefs-path">
            {label}: <span>{path}</span>
          </p>
        ) : null,
      )}
      </div>
    </div>
    </div>
  );
}
