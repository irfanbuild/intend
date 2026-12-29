# Intend
## Look up before the next tab.

A desktop companion for the little gaps between things. Write one sentence in the morning. Leave it where you tend to drift. At the next gap, reading it may be all you need.

![The day, desktop companion and quick capture](Intend.png)

**Start with [the interactive walkthrough](Intend.html)** in a desktop browser. Choose Morning and write a sentence. Press Enter, then click the small pen. Try pressing Enter without writing anything. Open it again and type a thought. Click the sentence on the desktop and choose Review today.

The walkthrough contains a fictional sample day. The top and bottom strips belong to the demo. The browser simulates the desktop, tray and reader. The shortcut works only while the page receives the keys. Demo times are illustrative, history has one previous day, and all edits clear on reload. Use sample text. Quit is simulated. No installation, external fonts, background process or network calls.

**Implementation direction (29 December 2026):** Tauri 2 + React + TypeScript + Vite, with a Rust/SQLite local backend. Prefer this stack for agent-assisted development speed and visual fidelity. Validate desktop integration on Ubuntu Wayland first. The original Qt proposal is retained for reference, not as the selected implementation. See the decision note in [Architecture](02-Architecture.md#decision-update-tauri-first).

| For | Open |
| --- | --- |
| Product decisions, scope and daily behaviour | [Product and interaction spec](01-Product.md) |
| Stack comparison, desktop contracts, sources and storage | [Architecture](02-Architecture.md) |
| Seven-day release plan and tests | [Pilot plan](03-Pilot.md) |
| Implementation starting point | [SQLite schema](schema.sql) and [in-memory checks](check_schema.py) |
| Design review | [Nine 2400 × 1500 screens](screens/) and [overview](Intend.png) |
| Visual assets | [App mark](assets/Intend.svg), [tray template](assets/Tray.svg), [original landscape](assets/Landscape.png) |

The brief targets a desktop-only, open-source pilot. The native app has yet to be built. The visuals are design targets. The browser prototype and working SQLite schema are independent artifacts.
