# Seven days to a usable pilot

**Commit to a working daily loop on Ubuntu first.** Target Ubuntu 24.04 GNOME Wayland on a 1920 × 1200 laptop. Produce source builds for a Windows 11 PC, an Apple silicon Mac, a Linux X11 session and KDE Plasma Wayland. Advertise only configurations that pass. A signed public release across three operating systems is a separate milestone.

**Tauri update (29 December 2026):** Build with Tauri 2, React, TypeScript, Vite and Rust/SQLite using the [Tauri-first architecture decision](02-Architecture.md#decision-update-tauri-first). Keep the seven-day outcomes and acceptance tests below; Qt-specific implementation references are superseded. Day 1 must prove a minimal Tauri capture window, Wayland focus and a usable `--capture` fallback before committing to the UI build. On day 5, complete the Tauri/native desktop adapter and portal route (not QHotkey); on day 6, verify platform webview/runtime and SQLite packaging (not Qt plugins). Measure all related processes. Optional keep-above is pilot scope only where supported reliably. Defer cross-platform builds until the Ubuntu loop passes.

Assume one engineer comfortable with TypeScript and Rust, supported by coding agents, one focused week, access to test machines from day one and someone on each desktop who can try a candidate build. Without that access, label those targets unverified. CI compilation alone does not establish desktop support.

| Day | Build | Exit test |
| --- | --- | --- |
| 1 | Pin dependencies. Compile a tiny capture window with tray probe, a global key on one supported backend, installed Linux desktop entry and a second invocation via `--capture`. Try portal session and focus on GNOME and Plasma immediately. | Bring text entry up over an unrelated editor. Record which session accepts the first character, which needs a click and which cannot bind. Choose and document fallbacks now. |
| 2 | Land single-instance routing, local schema, migrations and draft store. Wire capture with Enter, Shift+Enter, Esc and retry. | Disconnect networking. Repeatedly submit, restart, interrupt a write and test a read-only data directory. No silent loss of a committed thought, empty event or double insert. |
| 3 | Build the morning view, skip, edit and moveable strip. Expose Hide, mask, reopen and Quit. Add one-time shortcut guidance. | Leave the main app closed for a real work session. Use the pen, launcher and keyboard independently. Verify that switching applications never causes the strip to take focus. |
| 4 | Build the day view, adjacent dates, reading and deletion, optional review, reopen and date rollover. | Start a thought before midnight, resume after midnight, change zone and reopen a closed day. No unexpected carry-forward or date reassignment. |
| 5 | Complete QHotkey integration and portal branch within a fixed time box. Handle denied shortcuts, lost tray hosts, IME composition, large text, sleep and multi-monitor changes. | The route shown in Preferences works on each tested desktop. Disable unreliable paths. Freeze features. |
| 6 | Run release builds on clean systems. Verify Qt platform and SQLite plug-ins. Measure idle resources and capture latency, review logs and record exact environments. | Someone other than the developer can run a build offline and complete the loop. If a target fails, publish the limitation with the source build. |
| 7 | Fix lost input, hidden windows, persistence and accessibility problems first. Package a private pilot, dependency notices, uninstall and data-removal instructions. | One genuine working day completed, including an empty pause and restart. Collect the first qualitative report. Decide which platforms qualify. |

## Hard cuts if time slips

- If direct portal activation still fails on day two, ship the named launcher and system shortcut recipe for that desktop. Mark native binding experimental or unavailable. Keep the same capture window.
- If custom window chrome costs a day, use normal native decorations. If packaging slips, provide reproducible source builds or a tested development bundle for the pilot. Defer installers, signing, notarisation and stores.
- Drop ornamental artwork and precise layout polish before sacrificing text safety, the compact surface, offline operation or an accessible route back in. If any committed thought is lost, stop the pilot and fix it.

## Verification sheet

Record build, OS, compositor, keyboard layout, input method, scale and device. Run once on each real target. All entries below are pending.

| Target | Required exercise | Status |
| --- | --- | --- |
| Ubuntu GNOME Wayland, extensions off | Test no tray, installed launcher, portal missing or refused, capture from a native Wayland app, user drag and resume. | Pending |
| KDE Plasma Wayland | Accept, rebind and revoke a shortcut. Restart portal, cross monitors, change workspace and test activation. | Pending |
| Linux X11 | Test occupied key, layout switch, native move, tray host restart and launcher handoff. | Pending |
| macOS | Switch Spaces and apps, type after invocation, test full screen, hide menu item, reopen from Dock and quit. | Pending |
| Windows 11 | Tray overflow, conflicting shortcut, two instances, foreground denial, 150% scaling and disconnected monitor. | Pending |

**Reliability gate.** Run 20 warm entries from another app per claimed keyboard route. Verify the first character goes into the intended field and each saved thought appears once. Check an empty Enter, repeated shortcut, non-Latin input and an emoji. A route that needs a click must say so. Test crash recovery separately from orderly quit.

**Resource targets, not results.** On release builds sample after a 60-second warm-up and five minutes idle, both with just the strip and after closing the day window. Aim for below 0.2% of one CPU core on average, under 100 MB private footprint (the maintainer, 29-12), and a warm invocation-to-focused-field p95 below 200 ms over 30 attempts on each claimed keyboard route. Report OS, hardware, measurement tool and metric. Track Linux private pages from smaps_rollup, macOS physical footprint and Windows private working set separately. These are different measurements. Include child processes, distinguish cold launch, and record denied focus separately. Measure in a test harness without storing text or shipping tracking.

## Does the cue work?

Invite five people who already recognise a particular drift moment. Start with their own example. On day one ask them to notice it as usual. On days two and three try the line visible and hidden in alternating order across participants. Keep the shortcut available both days. Do not add an in-app survey.

Ask each person to describe the last actual gap. “What did you reach for? When did you notice the choice? What happened next?” Then ask “Would you keep the strip where it is tomorrow?” Deliberately resting or choosing to watch a video counts.

For a directional pilot, continue if at least three people can describe a specific interruption of an automatic action and most want to keep a route available. If the visible line is usually covered or gets dismissed, test a different location before adding reminders. If the shortcut helps but the strip does not, make the strip optional by default. Five anecdotes guide the next iteration. They do not establish efficacy.
