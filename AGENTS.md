# Intend: rules for coding agents

Read before any change. Applies to every agent and every PR.

## What this is
A small local-first desktop companion. The spec is the source of truth: `docs/01-Product.md` (behaviour), `docs/02-Architecture.md` (the "Decision update: Tauri first" section wins over the Qt text below it), `docs/03-Pilot.md` (acceptance tests). Milestones and scope: `docs/PLAN.md`. Design targets: `docs/design/` (the HTML walkthroughs are references, never production code).

## Stack (pinned in lockfiles)
- Tauri 2, Rust stable, `rusqlite` with the `bundled` feature.
- React + TypeScript + Vite, npm (no pnpm/yarn). Keep dependencies few; every new one needs a one-line reason in the PR.
- Default palette **Pale blue**; Mist grey and Original sage are alternates. Tokens come from `palettes` in `docs/design/Intend-Mist-and-Sky.html`; implement as CSS custom properties.
- System sans and serif fonts. No web fonts, no CDN, no network calls at runtime.

## Hard rules
- Never lose a committed thought. Writes go through Rust only, serialized, in transactions, and the UI waits for commit acknowledgement before clearing or hiding.
- The webview gets a narrow typed command interface: no arbitrary SQL, no filesystem access. Tauri capabilities minimal per window.
- No telemetry, analytics, accounts, sync, AI, clipboard reads, window observation or text in logs.
- Do not intercept Enter during IME composition. Standard inputs, visible focus, keyboard reachable everything.
- The schema in `docs/schema.sql` is migration v1. Changes come as new numbered migrations, never edits to v1.
- No em dashes in UI copy. Copy comes from the spec; do not invent new copy, mark placeholders `TODO(copy)`.

## Working
- One branch and one PR per milestone or task, into `main`. Small commits with plain messages. No "Generated with" or co-author lines.
- Before opening a PR: `npm run lint`, `npm test`, `cargo test` (in `src-tauri`), `cargo clippy -- -D warnings`, `npm run tauri build -- --bundles deb` all pass. Paste the results in the PR body.
- Build and run on the Ubuntu GNOME test machine (Ubuntu 26.04, GNOME 50, Wayland). Screenshots of each surface go in the PR (`docs/screens-build/`), taken from the real app.
- If the spec is unclear, pick the simplest reading, note it under "Decisions" in the PR body, and carry on.
