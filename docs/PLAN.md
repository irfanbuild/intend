# Build plan

Builders write code on branches and open PRs; a reviewer reviews and merges. The maintainer uses it on the Ubuntu GNOME test machine daily as soon as M1 lands.

No separate spike: M1 builds the real thing and proves the capture route along the way.

## M1: the daily loop (first usable build)
- Tauri 2 + React + TS + Vite scaffold; Rust store on SQLite (schema v1, pragmas from `docs/schema.sql`, store tests porting `docs/check_schema.py`).
- Windows: **day** (morning mode when today has no intention, day mode otherwise), **companion strip** (60 px high, sentence + pen, mark is the drag handle, click words opens day), **capture** (sentence in view, empty Enter or Esc dismisses with no write, typing turns Return into Save & return, Shift+Enter newline, Esc or blur keeps a draft, drafts debounced 300 ms and restored with Discard).
- Day view: editable intention, today's thoughts, open or delete a thought with confirm, arrows to adjacent days that have content, Review today (optional "What stayed with you?"), Close the day (hides the strip until tomorrow), Reopen. Local date rollover per spec.
- Single instance; `intend --capture` from a second launch opens capture in the running app. Tray menu where a tray host exists (Pause or capture, Open day, Show or hide, Quit); the app stays reachable without a tray.
- Installed `.desktop` entry plus a "Intend Capture" launcher running `intend --capture`, so the maintainer binds Ctrl+Shift+Space in GNOME Settings. README section on binding it.
- Pale blue theme by default.
- Exit: `.deb` installs on the Ubuntu GNOME test machine; the maintainer sets a sentence, captures from another app with the shortcut, sees it in the day view after a restart.

## M2: daily comfort
- Preferences: palette, hide and mask (strip shows only the mark and "Intend"), shortcut status and the fallback recipe.
- Markdown mirror: one read-only `.md` file per day in a chosen folder (default `~/Documents/Intend/`), written after each commit. SQLite stays the source of truth.
- Remember strip position where the compositor allows; optional keep-above; launch at login.
- Resource and latency measurements per `docs/03-Pilot.md`.

## Later (ideas, not scheduled)
- Handwritten diary: longer entries, Logseq-style `[[links]]` between days and ideas. Decide then whether markdown becomes the source of truth.
- macOS (corporate Mac) and Windows (VM) builds.
