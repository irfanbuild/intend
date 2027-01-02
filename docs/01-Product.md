# The space between two things

Imagine a meeting ends four minutes early. You reach for a new tab. Just beside the browser you catch your own words, **Look up before the next tab.** You look out the window. You come back and read the news anyway, this time by choice.

Intend did its job. It has nothing to record.

## Three decisions

1. **Put the cue at the fork.** Let someone place their sentence beside the browser, close to the spot where their hand goes next. A sticky note on an empty desktop is easy to miss. Keep the line present in a normal, compact window and allow other windows to cover it. The first-run hint is “Put this where your attention wanders.” Show it once, anchored to the move handle.
2. **Give the shortcut an empty action.** Every capture starts with the sentence in view. Enter on a blank line takes you straight back. Typing changes the button from Return to Save & return. No empty event, pause counter, reward or confirmation screen. This is the one interaction worth protecting.
3. **Let the day end.** Closing the day removes the companion until tomorrow. Skipping a review has the same standing as writing one. A day with no entries never becomes a gap in a calendar.

There is a real limit to this idea. People who drift without ever seeing the line or invoking the shortcut may get little value. Test that problem before building a dashboard. Intend never infers intent from which site someone visits. A video can be exactly the break someone meant to take.

## The daily experience

| Moment | What happens | How to leave |
| --- | --- | --- |
| [First opening](screens/01-morning.png) | One question, “What will you do in the gaps?” The empty field hints “Before I open another tab, I’ll…” No account, tour, template gallery or permissions wall. | Enter sets the line. Skip for now keeps capture available. Below it, one optional question a day; an answer is saved as a thought. |
| [During work](screens/02-companion.png) | An unanimated strip shows the sentence and a pen. Drag the mark. Click the words to open the day. The pen opens capture. Right-click or the keyboard menu exposes Hide and Preferences. | No action needed. Hide leaves the launcher and any available shortcut in place. |
| [At a transition](screens/03-pause.png) | The shortcut, pen and menu all lead to the same focused field. The line is already there. Without an intention, the heading reads “Take a moment.” | Empty Enter or Esc dismisses immediately. No write. |
| [Something worth keeping](screens/04-capture.png) | Plain text, automatic timestamp. Enter commits. Shift+Enter inserts a newline. Typed text never becomes an item someone must process. | Dismiss only after commit. Esc preserves a draft, as does losing focus. Return to the invoking surface when the OS allows. |
| [Open day](screens/05-day.png) | One window shows the editable intention and today's thoughts. Click a row to read it fully or delete with confirmation. Arrows visit adjacent days with content. No infinite feed. | Close the window to return to the companion. Quit remains explicit. |
| [Evening](screens/06-evening.png) | Review today reveals one question below the same thoughts. “What stayed with you?” The response is optional. The only scheduled prompt is the check-in on the strip, which can be turned off. | Close the day saves any response and tucks the strip away. Back keeps a draft. |
| [Menu](screens/07-tray.png) and [preferences](screens/08-settings.png) | Pause or capture, Open day, Show or hide, Preferences, Quit. Masking shows only the mark and “Intend” on the strip. Show the actual bound key or the fallback route. | The menu and its tooltip never include private text. Masking leaves deliberately opened windows readable. |
| [After closing](screens/09-closed.png) | Opening the day shows the reflection. Reopen allows changes. A late thought can still be saved without bringing the companion back. | At the next local date, clear yesterday’s sentence. Show “Set an intention” only if the strip was enabled. No automatic editor or reminder. |

**The first run is voluntary.** Launching normally opens the morning view on a fresh day. A direct capture invocation always goes straight to the field, even on day one. On the first successful set, show a small inline offer to enable the shortcut and explain the OS prompt before requesting it. The ordinary launcher and pen work if declined. Never ask again automatically. Start at login is optional later. The pilot runs until Quit or logout.

**A sentence can change.** Editing replaces today's line in place, leaving thoughts alone. No version history. Use an example tied to a moment, such as “Let them finish before I answer” or “Stand up when the call ends.” Accept other wording. Aim for one line, with a 72-character guide. Elide by measured width on the strip and show the full sentence on invocation. Support paste and composition. Never silently truncate.

## Visual specification

The small sun above two strokes of land echoes the paper landscape in the day view. It is a static landmark, never a progress indicator. The tray uses a single-colour version. The outside wallpaper and reader are staging for the mockups. The product never changes the desktop, observes other windows, takes screenshots or blurs the system. Give the design its identity inside its own bounds.

| Element | Design target in logical pixels |
| --- | --- |
| Companion | 60 high, roughly 300–480 wide. 44 wide minimum pen target. The mark is the drag handle. Keyboard users retain the native window move menu. |
| Pause | 636 × 238 nominal. Intention at 25, input at 21. Grow to fit long text before scrolling. No transparency dependency. |
| Day | 888 × 750 nominal. 72 side margins, 744 reading width, 40 serif intention, 25 section titles, 17 body, 15 metadata. Use a shorter art band on small displays and allow the content to scroll. |
| Surface | Warm white #FFFEFA, ink #233B34, muted text #5B6B64, action #2C5547, hairlines #E5E8E2. Clay #D47543 only in the mark or artwork. |
| Type | Mockups use IBM Plex Sans and Liberation Serif. For the pilot use system sans and serif with script fallback. Check actual widths, enlarged text and right-to-left input. |
| Motion and access | No idle animation. Standard text widgets, labelled controls, visible keyboard focus, logical Tab order, OS high-contrast colours and native window chrome when required. No hover-only action. With large text, reflow before clipping. |

## Scope by consequence

| Priority | Ship or defer | Reason |
| --- | --- | --- |
| P0 | One editable line, skip, desktop strip, hide and mask | Covers the moment before the reflex and respects shared screens. |
| P0 | One shortcut where supported, pen, menu or launcher, immediate local capture, recoverable draft | People can return without opening the full window. Any saved thought must survive restart. |
| P0 | One day view, adjacent saved days, delete a thought or day, optional reflection, reopen, local rollover | People can find or remove their words and leave without maintenance. |
| P0 | Offline storage, safe single instance, explicit Quit, visible failure and retry, keyboard access | Losing a thought or stranding a hidden app breaks trust. |
| P1 | Remember placement where supported, optional keep-above, launch at login, custom shortcut recorder, Markdown export | Add after testing what actually gets in the way. A system-level shortcut fallback ships in P0. |
| Experiment only | An opt-in blank new-tab page showing only the sentence | Try only if users repeatedly miss the cue in maximised browsers. Requires a separate browser privacy and integration review. |
| Exclude | Tasks, reminders, streaks, scoring, finished-day counts, feeds, tags, goal trees, quotes, AI prompts, site detection, blocking, mobile apps, accounts and sync | Each adds work, surveillance, interruption or platform scope without improving the initial test. |

Keep the full app useful in under a minute. The companion should still earn its place on a day when the full app is never opened.
