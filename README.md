<h1><img src="public/Intend.svg" width="40" alt=""> Intend</h1>

Your intention for the day, just above your tabs.

Linux · macOS · Windows · MIT · No account · No telemetry

<p align="center"><img src="docs/readme/totem.png" width="560" alt="A small spinning top on a desk, drawn in pale blue"></p>

## The totem

In *Inception*, each of the team carries a totem. It is a small, ordinary object, a top, a die, a chess piece, but only its owner knows exactly how it feels in the hand, how it falls, how it spins. When the layers of dreams start to blur, the totem is how they tell what is real. One look, and they know whether they are living their own life or wandering through someone else's design.

A working day has its own layers. Work, messages, news, family plans, a video someone sent, an inbox that never empties. Each window is a small world with its own urgency, and it is easy to drift from one to the next for hours without ever choosing where the attention goes.

Intend is a totem for the desktop.

## What it is

One sentence, written in the morning, that stays in sight all day.

It sits in a slim strip just above the tabs, quiet and always there. A glance is enough to tell whether the day is still going in the direction chosen that morning, or somewhere else entirely.

It does not block sites or count minutes. It only remembers what the day was meant to be about, and now and then asks if you are still with it.

![Ctrl+Shift+Space opens the capture box over a busy desktop; a thought is typed and saved, and the box disappears](docs/readme/capture.gif)

## How it helps

**Morning.** Write one sentence about how today should be spent. A question below it is there if you want somewhere to start.

<img src="docs/readme/companion.png" width="420" alt="The strip: Close the laptop when lunch is ready.">

**All day.** The sentence stays above everything else. When something pulls you away, press `Ctrl+Shift+Space` (`Cmd+Shift+Space` on Mac), write down what happened and press Return. The note is saved and you are back where you were. Esc keeps it as a draft for later.

**Check in.** Every 90 minutes the strip asks "Still with it?": Yes, Drifted or Later. Change how often, set quiet hours or turn it off in Preferences.

<img src="docs/readme/check-in.png" width="320" alt="The strip asking Still with it, with Yes, Drifted and Later">

**Evening.** Read back the moments you caught. Ask what stayed with you, then close the day. Tomorrow's sentence can be written tonight, ready for the morning.

<table><tr>
<td><img src="docs/readme/day.png" alt="The day view with captured thoughts"><br><sub>The day, and the moments noticed</sub></td>
<td><img src="docs/readme/day-calendar.png" alt="The calendar"><br><sub>Look back, or leave tomorrow's sentence ready</sub></td>
</tr></table>

## Yours, and only yours

No account, no sync, no analytics.

Everything stays on your computer: a local SQLite database and a plain Markdown file per day in `~/Documents/Intend`, readable without Intend.

It uses around 100 MB of memory and almost no CPU when idle, though this varies by system.

It is there when you need it. The rest of the time, it stays out of the way.

## Install

Download the latest installer from [Releases](https://github.com/irfanbuild/intend/releases/latest). The builds are unsigned for now.

### Linux (.deb)

Download `Intend_<version>_amd64.deb`, then:

```
sudo apt install ./Intend_<version>_amd64.deb
```

Remove the app with `sudo apt remove intend`. Your journal stays.

### macOS (.dmg)

Download `Intend_<version>_universal.dmg`. The first time, right-click the app and choose **Open**.

### Windows (.msi or .exe)

Download the `.msi` or the `-setup.exe`. If SmartScreen appears, choose **More info**, then **Run anyway**.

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
