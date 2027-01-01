# Desktop architecture

## Decision update: Tauri first

**29 December 2026 — Select Tauri 2 + React + TypeScript + Vite + Rust + SQLite for the pilot, subject to a day-one desktop-integration spike.** This supersedes the Qt recommendation below. The Qt analysis is retained as a fallback and a record of the original tradeoffs.

The priority is rapid, agent-assisted implementation, while preserving the refined visual design. Use the HTML walkthroughs as design references, not as production UI code. Build accessible React components with shared theme tokens; support the existing Sage, Mist Grey and Pale Blue palettes. Use normal HTML text inputs with IME support.

- **Frontend:** React/TypeScript/Vite, bundled locally. Keep the day, companion and capture surfaces small and independent. No frontend framework-specific business logic in the storage layer.
- **Desktop shell:** Tauri 2; one logical application instance. Isolate tray, window lifecycle, shortcuts, focus, activation and `--capture` handoff behind a Rust desktop adapter. System webviews may have separate processes; measure the complete process tree rather than promising one OS process.
- **Application and storage:** Rust owns local-date handling, domain commands, serialized SQLite writes, draft recovery, migrations and commit acknowledgement. Reuse `schema.sql` and its invariants. Expose a narrow, typed command interface to the frontend; no arbitrary SQL or filesystem access from the webview. Restrict Tauri capabilities to the minimum required by each window. Check-in prompts are held in Rust until the companion acknowledges them; quitting mid check-in records nothing.
- **Privacy:** Local-first, offline, no backend service, accounts, telemetry or AI runtime. Preserve the existing privacy and data-safety contracts. Markdown export is a pre-public-release priority.
- **Day-one gate:** Verify capture from another native app on Ubuntu GNOME Wayland, focus/first-character delivery, single-instance `--capture`, tray-independent recovery, companion movement, optional keep-above where supported, and idle resource use. Do not assume the Tauri global-shortcut plugin supports Wayland; probe the desktop portal and retain the installed Capture launcher/system shortcut fallback. Do not promise permanent visibility or focus when the compositor denies it.

Proceed with Tauri if the essential daily loop and a reliable capture route pass the spike. If a direct shortcut fails, test the launcher fallback before reconsidering the stack; return to Qt only if a comparative prototype demonstrates a material advantage. Do not reopen the framework debate without evidence. Pin actual dependency versions after the spike and keep the existing resource targets as measurements, not promises.

## Original Qt proposal (reference only)

**Choose C++17, Qt 6 Widgets, CMake and SQLite.** Build one resident process per signed-in user. Start with a supported Qt 6.12.x build available to the project and pin the exact patch and dependency revisions after the first platform test. Ship the same three small surfaces everywhere. Keep all OS differences behind one desktop adapter.

This choice assumes one engineer comfortable with C++ and Qt. The rationale is a small always-resident UI, built-in text editing, tray abstraction, a SQL driver and a Linux D-Bus path in one toolkit. It is a design judgement. No memory or speed comparison has been measured. Verify the [Qt platform matrix](https://doc.qt.io/qt-6/supported-platforms.html), [release availability](https://doc.qt.io/qt-6/qt-releases.html) and [Widgets](https://doc.qt.io/qt-6/qtwidgets-index.html) for the exact build.

## Alternatives considered

| Option | Why it could win | Decision for this pilot |
| --- | --- | --- |
| Qt Widgets | Ordinary desktop windows, text controls and menus. No embedded browser required. | Choose. Budget for CMake, plug-in packaging, native appearance differences and a Wayland adapter. The compact strip needs custom layout and painting. |
| Tauri 2 with plain HTML/CSS | Attractive for a team fluent in Rust and web UI. The walkthrough's visual language transfers well. | Second choice. [System webviews](https://v2.tauri.app/reference/webview-versions/) vary. The [shortcut plug-in manifest](https://docs.rs/crate/tauri-plugin-global-shortcut/latest/source/Cargo.toml) depends on [global-hotkey](https://github.com/tauri-apps/global-hotkey), whose Linux support table specifies X11. Budget for a native Wayland route. |
| Electron | Best time-to-first-demo for a JS-only team. Its [current shortcut API](https://www.electronjs.org/docs/latest/api/global-shortcut) handles the Wayland portal and describes the app identity requirements. | Use if the week is fixed and nobody can own Qt. [Chromium's process model](https://www.electronjs.org/docs/latest/tutorial/process-model) adds resident components to measure. [Window coordinates](https://www.electronjs.org/docs/latest/api/browser-window) remain constrained on Wayland. |
| Three OS-specific apps | Maximum freedom for desktop integration. | Three toolchains and three sets of UI decisions are poor use of a seven-day pilot. Revisit only a failing adapter. |

For open-source distribution, propose MPL-2.0 for Intend's own code. Dynamically link eligible Qt modules. Include source, build instructions, dependency licences and notices, and review the exact distribution against [Qt's terms](https://www.qt.io/development/open-source-lgpl-obligations) before public release. The licence choice is a proposal.

## Runtime boundaries

| Owner | Responsibility |
| --- | --- |
| Desktop adapter | Receives the shortcut, menu, normal launch and `intend --capture`. Exposes actual shortcut status, tray availability, activation outcome and move support. It never sees a thought body. |
| Application controller | Owns one selected day, active draft IDs, previous surface and window lifetime. Checks the local date on activation, resume, save and a single scheduled date boundary. Coalesces repeated invocations. |
| Views | A normal day window, a small companion window and one reusable capture window. Morning and review are modes of the day window. Preferences is a native dialog. Use [QPlainTextEdit](https://doc.qt.io/qt-6/qplaintextedit.html) with accessible names and standard IME support. Never intercept Enter during input composition. |
| Store | One serialized writer owns a [QSQLITE](https://doc.qt.io/qt-6/sql-driver.html) connection, created and used on its [own thread](https://doc.qt.io/qt-6/qsqldatabase.html). Bound queries, checked commits, versioned migrations and queued acknowledgements. The UI never shares a live query. |

Keep capture warm. Build the large window only when requested and release the artwork and hidden day view if memory warrants. No web server, work queues outside the process, file watcher, updater, AI runtime or polling timer. Decode the illustration at the displayed size. Never repaint a stationary strip on a timer.

**Single instance.** Hold a [QLockFile](https://doc.qt.io/qt-6/qlockfile.html) for the writer lifetime. A second process forwards only Open or Capture through [QLocalServer](https://doc.qt.io/qt-6/qlocalserver.html) and waits briefly for acknowledgement. Use a per-user endpoint, UserAccessOption on Windows and a short, user-owned 0700 directory on Unix. Qt's socket permission flags alone are insufficient on macOS. Reject unknown input. No content in command lines or responses. During startup retry the existing endpoint briefly. Never remove a live lock or start a competing writer. If handoff fails, tell the user to reopen the running app.

## Platform agreement

Persistent means a normal movable window that remains available while Intend runs. It may be covered. No promise of a reserved desktop layer, permanent corner, visibility above full-screen apps, presence across workspaces or focus theft. An OS widget API is unnecessary.

| Environment | Presence and capture | Failure path to test |
| --- | --- | --- |
| Windows | [QSystemTrayIcon](https://doc.qt.io/qt-6/qsystemtrayicon.html), ordinary compact window, QHotkey. Verify registration and the first character on each keyboard layout. | [RegisterHotKey](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-registerhotkey) can collide. [Foreground activation](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setforegroundwindow) can be denied. Keep taskbar and Start menu access, including a Capture shortcut. |
| macOS | Menu-bar item with explicit menu, ordinary window, QHotkey. Do not hide the Dock during the pilot. Test switching apps and Spaces. | Qt maps [Tool windows](https://doc.qt.io/qt-6/qt.html#WindowType-enum) to panels that can disappear on deactivation or float above normal windows. Use an ordinary window for the strip. Keep Dock reopen and menu capture. |
| Linux X11 | [QHotkey](https://github.com/Skycoder42/QHotkey) with Qt 6 selected explicitly. Test collisions, keyboard layout changes and the window manager. Use tray only where hosted. | A topmost hint is advisory. Offer a normal window and a desktop shortcut bound to the installed executable with `--capture`. |
| Linux native Wayland | Detect the active Qt backend and session. Avoid assuming that XWayland can capture keys from native clients. Probe the [GlobalShortcuts portal](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.GlobalShortcuts.html) through [Qt D-Bus](https://doc.qt.io/qt-6/qtdbus-index.html). | On missing portal, refusal, timeout or an empty binding, display “Shortcut unavailable. Use the pen or bind intend --capture in system settings.” Provide a separate Capture launcher. A compositor can still require clicking the window. |
| Linux without a usable tray | Keep the app in task switching. A normal launch reopens the day. Test stock GNOME without extensions and Plasma separately. | Qt documents [tray host and GNOME activation differences](https://doc.qt.io/qt-6/qsystemtrayicon.html). Never require a particular tray click. Minimise the last accessible window if there is no verified way back. |

**Shortcut contract.** Suggest Ctrl+Shift+Space on Linux and Windows, Control+Shift+Space on macOS. Check conflicts, input sources and assistive shortcuts first. Let the desktop choose another binding. Report only the actual shortcut. A registered binding and successful focus are separate outcomes. If activation is denied, keep a normal reachable window with “Click to type” and no false caret. Never synthesize input, intercept unrelated keystrokes, elevate privileges or install a keyboard listener. Dismiss to the previous surface where allowed. Never force another app to the foreground.

**Wayland sequence.** Install a stable reverse-DNS desktop identity, matching the launcher and [Qt desktop file name](https://doc.qt.io/qt-6/qguiapplication.html#desktopFileName-prop). Inspect portal version. With explicit opt-in, create a session, listen for request responses, list existing shortcuts and bind the single capture action if needed. Bind at most once per session. Confirm that the result includes the action and display its trigger description. Handle Activated, ShortcutsChanged, session closure and service restart. Pass an activation token through a supported platform integration if supplied and validated. Test this bridge before promising keyboard-only capture. A [token can be ignored](https://wayland.app/protocols/xdg-activation-v1). If the Qt build cannot consume it reliably, expose click-to-focus and keep the launcher. Use [startSystemMove](https://doc.qt.io/qt-6/qwindow.html#startSystemMove) from a real drag gesture. On refusal keep native decorations. Never restore screen coordinates on Wayland.

**Lifecycle.** Disable [quit on last window closed](https://doc.qt.io/qt-6/qguiapplication.html#quitOnLastWindowClosed-prop) only with a reachable return path. Keep Quit in the main window menu and tray. On explicit quit, flush pending writes before releasing the shortcut, portal session, socket and lock. Do not ask a desktop user to install an extension.

## Local data contract

Use [schema.sql](schema.sql) and run `python3 check_schema.py` for in-memory checks. Place `intend.sqlite3` under [QStandardPaths AppLocalDataLocation](https://doc.qt.io/qt-6/qstandardpaths.html). Use an app-specific private directory. Keep only visibility, masking, shortcut preference and setup flags in [QSettings](https://doc.qt.io/qt-6/qsettings.html). No journal text in settings.

| Record | Identity and rule |
| --- | --- |
| days | Local ISO date. Optional intention, optional reflection, nullable closed time, last update. NULL closed time means open. Never pre-create empty days. |
| thoughts | Random UUID, associated date, UTC milliseconds, original UTC offset in minutes, plain body. Index by day, time and ID. Do not move old entries when a user travels. |
| drafts | One provisional row per editor. Stable UUID, date and offset at first input, start and update times, raw text. Independent of days so an abandoned draft never creates a historical entry. |

1. Check the calendar date in application code. Use the local date at first input for a capture. A draft spanning midnight retains that date and shows it on recovery. An intention or review being edited remains attached to the explicitly displayed day. A fresh invocation uses today's date. Recompute after suspend, time-zone changes and date boundaries. Never add a fixed 24 hours to find midnight.
2. Keep raw text in memory, debounce nonempty draft writes by 300 ms, then flush on Esc, focus loss and orderly exit. Serialize pending writes by editor generation. Cancel stale debounce callbacks before submit. A crash before the first flush may lose the last keystrokes. On reopening, restore the draft with a visible Discard action. If the user clears an existing draft, remove it. An empty pause with no draft writes nothing.
3. Trim Unicode whitespace for validation. In one transaction upsert the day without replacing existing fields, insert the thought using its stable ID, verify any duplicate matches the same payload, and remove only the matching draft. For reflection, update the text and closed time together. Wait for commit before hiding or clearing. On error preserve the field with “Couldn’t save. Your text is still here.” Offer Retry and Copy. No automatic clipboard access.
4. Confirm deletion. Delete the day's drafts explicitly and cascade its thoughts in the same transaction. Invalidate in-memory edits first so a delayed write cannot resurrect them. Refuse a newer database format. Never silently recreate a corrupt database.
5. Enable [foreign keys](https://www.sqlite.org/foreignkeys.html) per connection. For a single user choose rollback journaling and [synchronous EXTRA](https://www.sqlite.org/pragma.html#pragma_synchronous). Check open, migration and write errors. Back up a closed database before migrations. The included tests exercise constraints, retries and transaction rollback. They do not simulate a power failure.

**Privacy boundary.** No account, telemetry, web requests, browser history, app identification, screen sampling, clipboard monitoring or text in logs. Store locally as ordinary SQLite. No app-level encryption in this pilot. Anyone with access to the unlocked profile, database or its backups may read it. Local deletion cannot erase prior backups. Explain this before inviting sensitive entries. Use generic window titles and do not rely on masking to protect open windows during screen sharing.

Documentation reviewed 28 December 2026. The links describe toolkit and protocol behaviour. Actual builds, shortcut delivery, packaging and resource use require the checks in the pilot plan.
