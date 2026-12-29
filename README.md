<h1><img src="public/Intend.svg" width="40" alt=""> Intend</h1>

Your intention for the day, just above your tabs.

Linux · macOS · Windows · MIT · No account · No telemetry

![Intend on a busy desktop: the day's sentence above the tabs and the capture box open](docs/readme/hero.png)

## Why I built Intend

It's New Year's Day. I want to spend my days a little more intentionally.

Then I open my laptop. Work, messages, news, family plans. Everything is a tab away. Sometimes I look up and realise I've been busy for hours without really choosing what to give my attention to.

In *Inception*, the characters carry a totem, a small personal object that helps them tell whether they're dreaming.

I wanted something similar for my desktop. Something quiet that reminds me of the direction I chose before the day got busy.

Intend is that for me.

**It doesn't tell me what to do. It reminds me what I meant to do.**

## How it works

**Morning**

Write one sentence about how you want to spend today.

<img src="docs/readme/companion.png" width="420" alt="The strip: Close the laptop when lunch is ready.">

**All day**

Your sentence stays in sight, above your tabs. When something pulls you away, press `Ctrl+Shift+Space` (`Cmd+Shift+Space` on Mac), write a thought and press Return.

You're back where you were. Press Esc if you'd rather finish writing later.

**Evening**

Read what you've captured. Ask yourself what stayed with you, then close the day. You can leave tomorrow's sentence ready if you like.

<table><tr>
<td><img src="docs/readme/day.png" alt="The day view with captured thoughts"><br><sub>Your day, and the moments you noticed</sub></td>
<td><img src="docs/readme/day-calendar.png" alt="The calendar"><br><sub>Look back, or leave tomorrow's sentence ready</sub></td>
</tr></table>

## Yours, and only yours

No account, no sync, no analytics.

Your words stay on your computer, in a local SQLite database and plain Markdown files in `~/Documents/Intend`. You can read your entries without Intend.

It uses around 100 MB of memory and almost no CPU when idle, though this varies by system.

It's there when you need it. The rest of the time, it stays out of your way.

## Install

CI builds unsigned packages. Download the artifact from the latest green CI run on `main`.

### Linux (.deb)

Download the `intend-deb` artifact (`gh run download <run-id> -n intend-deb`), then:

```
sudo apt install ./Intend_<version>_amd64.deb
```

Remove the app with `sudo apt remove intend`. Your journal stays.

### macOS (.dmg)

Download the `intend-dmg` artifact. The build is unsigned. The first time, right-click the app and choose **Open**.

### Windows (.msi or .exe)

Download the `intend-windows` artifact. The build is unsigned. If SmartScreen appears, choose **More info**, then **Run anyway**.

## Shortcut

The pen on the strip, the tray menu, and **Capture a thought** in the Intend launcher's right-click menu open the same capture field.

A second launch of `intend --capture` opens capture in the running app.

### Linux

Open **Preferences** and use **Set up Ctrl+Shift+Space**. It adds a GNOME custom shortcut that runs `intend --capture`, unless one exists or the keys are already taken.

To do it by hand: **Settings → Keyboard → View and Customise Shortcuts → Custom Shortcuts**, add `Intend Capture` with the command `intend --capture` and the keys `Ctrl+Shift+Space`.

### macOS and Windows

Intend registers the capture shortcut itself: **Cmd+Shift+Space** on macOS, **Ctrl+Shift+Space** on Windows. Preferences shows that shortcut.

## Your data

- **Linux:** the journal is `~/.local/share/app.intend.desktop/intend.sqlite3` (folder 0700, file 0600). Settings are `flags.json` in the same folder and hold no journal text. A read-only markdown copy of each day is in `~/Documents/Intend/`.
- **macOS:** the journal is in `~/Library/Application Support/app.intend.desktop/`. A read-only markdown copy of each day is in `~/Documents/Intend/`.
- **Windows:** the journal is in `%LOCALAPPDATA%\app.intend.desktop\`. A read-only markdown copy of each day is in Documents\Intend.
- **Remove your data:** quit Intend, then delete the journal folder and the Intend documents folder. Backups you made elsewhere are not touched. There is no app-level encryption: anyone with access to your unlocked account can read these files.
- **Launch at login:** toggle it in Preferences. On Linux it writes `~/.config/autostart/intend.desktop` and starts with `--background` (strip only).

## Build from source

Need Node.js, npm, and a stable Rust toolchain. Linux also needs the [Tauri 2 system packages](https://v2.tauri.app/start/prerequisites/) (`libwebkit2gtk-4.1-dev`, `build-essential`, `libssl-dev`, `librsvg2-dev`, `libayatana-appindicator3-dev`, `libxdo-dev`). macOS needs Xcode Command Line Tools. Windows needs the MSVC build tools and WebView2.

```
npm install
```

Linux:

```
npm run tauri build -- --bundles deb
```

The package is written under `src-tauri/target/release/bundle/deb/`.

macOS:

```
npm run tauri build -- --bundles dmg
```

Windows:

```
npm run tauri build -- --bundles msi,nsis
```

## Docs

- Product and interaction spec: [docs/01-Product.md](docs/01-Product.md)
- Architecture: [docs/02-Architecture.md](docs/02-Architecture.md)
- Pilot plan and acceptance tests: [docs/03-Pilot.md](docs/03-Pilot.md)
- Build plan: [docs/PLAN.md](docs/PLAN.md)
- Design targets: [docs/design/](docs/design/)

## Licence

MIT. Built with Tauri, React, Rust and SQLite.
