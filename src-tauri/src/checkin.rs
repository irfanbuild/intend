//! Check-in schedule: one sleeper thread, no busy polling.
//!
//! Fires only while today's intention is set, the strip is shown and not masked,
//! the master toggle is on, and local time is outside quiet hours. A due time
//! missed by more than ten minutes (suspend, idle) is skipped.
//!
//! Each prompt gets a pending id. Answers and the unanswered Later timeout
//! consume that id once. Quitting mid check-in records nothing.

use crate::clock;
use crate::flags::{parse_hhmm, Flags};
use crate::AppState;
use chrono::{Local, Timelike};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};
use uuid::Uuid;

pub const LATE_GRACE_MS: i64 = 10 * 60 * 1000;
pub const SHOW_ACK: Duration = Duration::from_secs(5);
pub const ASK_TIMEOUT: Duration = Duration::from_secs(25);
const NOTE_GRACE: Duration = Duration::from_secs(120);
const IDLE_WAIT: Duration = Duration::from_secs(45);
const CHECKIN_SECS_MIN: i64 = 10;
const CHECKIN_SECS_MAX: i64 = 86_400;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingPrompt {
    pub id: String,
    pub local_day: String,
    pub at_ms: i64,
    pub offset_minutes: i32,
}

pub struct CheckinRuntime {
    inner: Mutex<CheckinInner>,
    cv: Condvar,
    content_ready: AtomicBool,
}

struct CheckinInner {
    due_ms: Option<i64>,
    showing: bool,
    finished: bool,
    answered: bool,
    shown: bool,
    pending: Option<PendingPrompt>,
    generation: u64,
}

impl CheckinRuntime {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(CheckinInner {
                due_ms: None,
                showing: false,
                finished: false,
                answered: false,
                shown: false,
                pending: None,
                generation: 0,
            }),
            cv: Condvar::new(),
            content_ready: AtomicBool::new(false),
        }
    }

    pub fn showing(&self) -> bool {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).showing
    }

    pub fn content_ready(&self) -> bool {
        self.content_ready.load(Ordering::SeqCst)
    }

    pub fn set_content_ready(&self, ready: bool) {
        self.content_ready.store(ready, Ordering::SeqCst);
    }

    pub fn wake(&self) {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.generation = inner.generation.wrapping_add(1);
        self.cv.notify_all();
    }

    pub fn reschedule_from_now(&self, interval_ms: i64) {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if !inner.showing {
            inner.due_ms = Some(next_due_from(clock::now_ms(), interval_ms));
        }
        inner.generation = inner.generation.wrapping_add(1);
        self.cv.notify_all();
    }

    pub fn finish(&self) {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.showing = false;
        inner.finished = true;
        inner.generation = inner.generation.wrapping_add(1);
        self.cv.notify_all();
    }

    /// Drop a live prompt without recording. Used on quit.
    pub fn abandon(&self) {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.pending = None;
        inner.showing = false;
        inner.shown = false;
        inner.answered = false;
        inner.finished = true;
        inner.generation = inner.generation.wrapping_add(1);
        self.cv.notify_all();
    }

    pub fn mark_answered(&self) {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.answered = true;
        inner.generation = inner.generation.wrapping_add(1);
        self.cv.notify_all();
    }

    pub fn ack_shown(&self, id: &str) -> bool {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let matches = inner
            .pending
            .as_ref()
            .map(|prompt| prompt.id == id)
            .unwrap_or(false);
        if matches {
            inner.shown = true;
            inner.generation = inner.generation.wrapping_add(1);
            self.cv.notify_all();
        }
        matches
    }

    /// Take the prompt for an answer and mark it answered under one lock, so the ask timeout
    /// can't slip in between.
    pub fn take_pending(&self, id: &str) -> Option<PendingPrompt> {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        match inner.pending.as_ref() {
            Some(prompt) if prompt.id == id => {
                let taken = inner.pending.take();
                inner.answered = true;
                inner.generation = inner.generation.wrapping_add(1);
                self.cv.notify_all();
                taken
            }
            _ => None,
        }
    }

    pub fn restore_pending(&self, prompt: PendingPrompt) {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if inner.pending.is_none() && inner.showing {
            inner.pending = Some(prompt);
            inner.answered = false;
        }
    }

    pub fn take_pending_any(&self) -> Option<PendingPrompt> {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .pending
            .take()
    }

    fn set_prompt(&self, prompt: PendingPrompt) {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.showing = true;
        inner.finished = false;
        inner.answered = false;
        inner.shown = false;
        inner.pending = Some(prompt);
        inner.due_ms = None;
    }

    fn shown(&self) -> bool {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).shown
    }

    fn answered(&self) -> bool {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .answered
    }
}

pub fn clamp_checkin_secs(secs: i64) -> i64 {
    secs.clamp(CHECKIN_SECS_MIN, CHECKIN_SECS_MAX)
}

pub fn parse_checkin_secs(raw: &str) -> Option<i64> {
    let secs = raw.parse::<i128>().ok()?;
    let secs = i64::try_from(secs).unwrap_or(if secs.is_negative() {
        CHECKIN_SECS_MIN
    } else {
        CHECKIN_SECS_MAX
    });
    Some(clamp_checkin_secs(secs))
}

pub fn interval_ms(flags: &Flags) -> i64 {
    if let Ok(raw) = std::env::var("INTEND_CHECKIN_SECS") {
        if let Some(secs) = parse_checkin_secs(&raw) {
            return secs.saturating_mul(1000);
        }
    }
    i64::from(flags.check_in_every) * 60 * 1000
}

pub fn local_minutes_now() -> u32 {
    let now = Local::now();
    now.hour() * 60 + now.minute()
}

/// Quiet hours wrap across midnight when start is after end (19:00-09:00).
/// Equal start and end means no quiet period. The end minute is exclusive.
pub fn in_quiet_hours(now_min: u32, start: &str, end: &str) -> bool {
    let Some(start) = parse_hhmm(start) else {
        return false;
    };
    let Some(end) = parse_hhmm(end) else {
        return false;
    };
    if start == end {
        return false;
    }
    if start < end {
        now_min >= start && now_min < end
    } else {
        now_min >= start || now_min < end
    }
}

pub fn is_late(now_ms: i64, due_ms: i64) -> bool {
    now_ms.saturating_sub(due_ms) > LATE_GRACE_MS
}

pub fn next_due_from(now_ms: i64, interval_ms: i64) -> i64 {
    now_ms.saturating_add(interval_ms.max(1))
}

/// How long the scheduler may sleep. A due time that cannot fire never
/// returns a zero wait: the caller reschedules and sleeps IDLE_WAIT.
pub fn scheduler_wait(
    enabled: bool,
    quiet: bool,
    showing: bool,
    allowed: bool,
    due_ms: Option<i64>,
    now_ms: i64,
) -> Duration {
    if !enabled || quiet || showing {
        return IDLE_WAIT;
    }
    match due_ms {
        Some(due) if due > now_ms => Duration::from_millis((due - now_ms) as u64).min(IDLE_WAIT),
        Some(_) if allowed => Duration::from_millis(0),
        Some(_) | None => IDLE_WAIT,
    }
}

pub fn due_blocked(due_ms: Option<i64>, now_ms: i64, allowed: bool, late: bool) -> bool {
    match due_ms {
        Some(due) if now_ms >= due && (!allowed || late) => true,
        None => true,
        _ => false,
    }
}

pub fn start(app: AppHandle) {
    cache_content(&app);
    std::thread::Builder::new()
        .name("intend-checkin".into())
        .spawn(move || run_loop(app))
        .expect("check-in thread");
}

pub fn cache_content(app: &AppHandle) {
    if let Some(state) = app.try_state::<AppState>() {
        cache_content_from_store(&state);
    }
}

fn cache_content_from_store(state: &AppState) {
    let ready = state
        .store
        .snapshot(None)
        .map(|snapshot| snapshot.strip_intention.is_some() && !snapshot.day_closed)
        .unwrap_or(false);
    state.checkin.set_content_ready(ready);
}

fn run_loop(app: AppHandle) {
    loop {
        cache_content(&app);
        refresh_due(&app);
        let wait = plan_wait(&app);
        sleep_until(&app, wait);
        if should_fire(&app) {
            fire(&app);
        } else {
            refresh_due(&app);
        }
    }
}

fn plan_wait(app: &AppHandle) -> Duration {
    let state = app.state::<AppState>();
    let flags = state.flags.lock().expect("flags").clone();
    let quiet = in_quiet_hours(local_minutes_now(), &flags.quiet_start, &flags.quiet_end);
    let inner = state
        .checkin
        .inner
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    scheduler_wait(
        flags.check_in,
        quiet,
        inner.showing,
        eligible_cached(&state, &flags),
        inner.due_ms,
        clock::now_ms(),
    )
}

fn sleep_until(app: &AppHandle, wait: Duration) {
    if wait.is_zero() {
        return;
    }
    let state = app.state::<AppState>();
    let inner = state
        .checkin
        .inner
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let gen = inner.generation;
    let deadline = Instant::now() + wait;
    let mut guard = inner;
    while Instant::now() < deadline {
        let remaining = deadline.saturating_duration_since(Instant::now());
        let (next, timeout) = state
            .checkin
            .cv
            .wait_timeout(guard, remaining)
            .unwrap_or_else(|e| e.into_inner());
        guard = next;
        if guard.generation != gen || timeout.timed_out() {
            break;
        }
    }
}

fn should_fire(app: &AppHandle) -> bool {
    let _ = crate::desktop::check_day_boundary(app);
    cache_content(app);
    let state = app.state::<AppState>();
    if state.checkin.showing() {
        return false;
    }
    let flags = state.flags.lock().expect("flags").clone();
    if !eligible_cached(&state, &flags) {
        return false;
    }
    if in_quiet_hours(local_minutes_now(), &flags.quiet_start, &flags.quiet_end) {
        return false;
    }
    let now = clock::now_ms();
    let mut inner = state
        .checkin
        .inner
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let interval = interval_ms(&flags);
    let due = match inner.due_ms {
        Some(due) => due,
        None => {
            inner.due_ms = Some(next_due_from(now, interval));
            return false;
        }
    };
    if now < due {
        return false;
    }
    if is_late(now, due) {
        inner.due_ms = Some(next_due_from(now, interval));
        return false;
    }
    true
}

fn eligible_cached(state: &AppState, flags: &Flags) -> bool {
    flags.check_in && !flags.masked && !flags.companion_hidden && state.checkin.content_ready()
}

fn fire(app: &AppHandle) {
    let prompt = PendingPrompt {
        id: Uuid::new_v4().to_string(),
        local_day: clock::today(),
        at_ms: clock::now_ms(),
        offset_minutes: clock::offset_minutes(),
    };
    let clock_label = format_clock_label(prompt.at_ms, prompt.offset_minutes);
    app.state::<AppState>().checkin.set_prompt(prompt.clone());
    let handle = app.clone();
    let event = CheckInEvent {
        id: prompt.id.clone(),
        clock: clock_label,
    };
    let _ = app.run_on_main_thread(move || {
        let _ = handle.emit_to("companion", "intend://check-in", event);
        let _ = crate::desktop::apply_companion_strip_size(&handle);
    });
    if !wait_for_shown(app) {
        drop_unshown(app);
        schedule_from_now(app);
        return;
    }
    wait_for_answer_or_finish(app);
    schedule_from_now(app);
}

fn wait_for_shown(app: &AppHandle) -> bool {
    wait_until(app, SHOW_ACK, |inner| inner.shown || inner.finished);
    app.state::<AppState>().checkin.shown()
}

fn wait_for_answer_or_finish(app: &AppHandle) {
    let answered_or_done = wait_until(app, ASK_TIMEOUT, |inner| inner.answered || inner.finished);
    let state = app.state::<AppState>();
    if state.checkin.answered() {
        // The ask timeout is done. The drift-note phase is the UI's 20 s idle timer.
        // The UI idle timer is 20 s; if the UI never reports back (reload, failed invoke), collapse anyway.
        let finished = wait_until(app, NOTE_GRACE, |inner| inner.finished);
        clear_prompt_flags(&state);
        if !finished {
            emit_end(app);
        }
        return;
    }
    if !answered_or_done {
        if state.checkin.shown() {
            if let Some(prompt) = state.checkin.take_pending_any() {
                let _ = state.store.record_check_in(
                    &prompt.id,
                    &prompt.local_day,
                    prompt.at_ms,
                    prompt.offset_minutes,
                    "later",
                );
            }
        } else {
            let _ = state.checkin.take_pending_any();
        }
        clear_prompt_flags(&state);
        emit_end(app);
        return;
    }
    clear_prompt_flags(&state);
}

fn wait_until(app: &AppHandle, timeout: Duration, done: impl Fn(&CheckinInner) -> bool) -> bool {
    let state = app.state::<AppState>();
    let deadline = Instant::now() + timeout;
    let mut inner = state
        .checkin
        .inner
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    while !done(&inner) && Instant::now() < deadline {
        let remaining = deadline.saturating_duration_since(Instant::now());
        let (next, _) = state
            .checkin
            .cv
            .wait_timeout(inner, remaining)
            .unwrap_or_else(|e| e.into_inner());
        inner = next;
    }
    done(&inner)
}

fn drop_unshown(app: &AppHandle) {
    let state = app.state::<AppState>();
    let _ = state.checkin.take_pending_any();
    clear_prompt_flags(&state);
    emit_end(app);
}

fn clear_prompt_flags(state: &AppState) {
    let mut inner = state
        .checkin
        .inner
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    inner.showing = false;
    inner.finished = false;
    inner.answered = false;
    inner.shown = false;
    inner.pending = None;
}

fn emit_end(app: &AppHandle) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        let _ = handle.emit_to("companion", "intend://check-in-end", ());
        let _ = crate::desktop::apply_companion_strip_size(&handle);
    });
}

fn schedule_from_now(app: &AppHandle) {
    let state = app.state::<AppState>();
    let flags = state.flags.lock().expect("flags").clone();
    let mut inner = state
        .checkin
        .inner
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    inner.due_ms = Some(next_due_from(clock::now_ms(), interval_ms(&flags)));
}

fn refresh_due(app: &AppHandle) {
    let state = app.state::<AppState>();
    let flags = state.flags.lock().expect("flags").clone();
    if !flags.check_in {
        state
            .checkin
            .inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .due_ms = None;
        return;
    }
    let now = clock::now_ms();
    let interval = interval_ms(&flags);
    let allowed = eligible_cached(&state, &flags)
        && !in_quiet_hours(local_minutes_now(), &flags.quiet_start, &flags.quiet_end);
    let mut inner = state
        .checkin
        .inner
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if inner.showing {
        return;
    }
    if due_blocked(
        inner.due_ms,
        now,
        allowed,
        inner.due_ms.is_some_and(|due| is_late(now, due)),
    ) {
        inner.due_ms = Some(next_due_from(now, interval));
    }
}

fn format_clock_label(at_ms: i64, offset_minutes: i32) -> String {
    clock::format_clock(&clock::today(), at_ms, offset_minutes)
}

#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct CheckInEvent {
    id: String,
    clock: String,
}

pub fn wake(app: &AppHandle) {
    if let Some(state) = app.try_state::<AppState>() {
        if state.checkin.showing() {
            let flags = state.flags.lock().expect("flags").clone();
            if !eligible_cached(&state, &flags) {
                let _ = state.checkin.take_pending_any();
                state.checkin.finish();
                let handle = app.clone();
                let _ = app.emit_to("companion", "intend://check-in-end", ());
                let _ = crate::desktop::apply_companion_strip_size(&handle);
            }
        }
        state.checkin.wake();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quiet_hours_wrap_across_midnight() {
        assert!(in_quiet_hours(19 * 60, "19:00", "09:00"));
        assert!(in_quiet_hours(23 * 60 + 30, "19:00", "09:00"));
        assert!(in_quiet_hours(0, "19:00", "09:00"));
        assert!(in_quiet_hours(8 * 60 + 59, "19:00", "09:00"));
        assert!(!in_quiet_hours(9 * 60, "19:00", "09:00"));
        assert!(!in_quiet_hours(12 * 60, "19:00", "09:00"));
        assert!(!in_quiet_hours(18 * 60 + 59, "19:00", "09:00"));
    }

    #[test]
    fn daytime_quiet_hours_do_not_wrap() {
        assert!(in_quiet_hours(13 * 60, "12:00", "14:00"));
        assert!(!in_quiet_hours(12 * 60 - 1, "12:00", "14:00"));
        assert!(!in_quiet_hours(14 * 60, "12:00", "14:00"));
        assert!(!in_quiet_hours(10 * 60, "10:00", "10:00"));
    }

    #[test]
    fn late_fire_skips_after_ten_minutes() {
        let due = 1_000_000;
        assert!(!is_late(due, due));
        assert!(!is_late(due + LATE_GRACE_MS, due));
        assert!(is_late(due + LATE_GRACE_MS + 1, due));
        assert_eq!(next_due_from(due, 90_000), due + 90_000);
    }

    #[test]
    fn blocked_due_never_busy_spins() {
        let now = 5_000_000;
        let due = now - 1_000;
        let wait = scheduler_wait(true, false, false, false, Some(due), now);
        assert_eq!(wait, IDLE_WAIT);
        assert!(!wait.is_zero());
        assert!(due_blocked(Some(due), now, false, false));
        let next = next_due_from(now, 90_000);
        let after = scheduler_wait(true, false, false, false, Some(next), now);
        assert!(!after.is_zero());
        assert_eq!(
            scheduler_wait(true, false, false, true, Some(due), now),
            Duration::from_millis(0)
        );
        assert_eq!(
            scheduler_wait(true, false, false, true, None, now),
            IDLE_WAIT
        );
    }

    #[test]
    fn debug_interval_seconds_are_clamped() {
        assert_eq!(clamp_checkin_secs(1), 10);
        assert_eq!(clamp_checkin_secs(30), 30);
        assert_eq!(clamp_checkin_secs(90_000), 86_400);
        assert_eq!(clamp_checkin_secs(-4), 10);
        assert_eq!(parse_checkin_secs("30"), Some(30));
        assert_eq!(parse_checkin_secs("1"), Some(10));
        assert_eq!(parse_checkin_secs("-4"), Some(10));
        assert_eq!(parse_checkin_secs("99999999999999999999"), Some(86_400));
        assert_eq!(parse_checkin_secs("nope"), None);
    }

    #[test]
    fn blocked_due_loop_never_returns_a_zero_wait() {
        let now = 5_000_000;
        let mut due = Some(now - 1_000);
        for _ in 0..50 {
            let wait = scheduler_wait(true, false, false, false, due, now);
            assert!(!wait.is_zero());
            if due_blocked(due, now, false, false) {
                due = Some(next_due_from(now, 90_000));
            }
        }
        assert!(!scheduler_wait(true, false, false, false, due, now).is_zero());
    }

    #[test]
    fn pending_prompt_is_consumed_once() {
        let runtime = CheckinRuntime::new();
        runtime.set_prompt(PendingPrompt {
            id: "p1".into(),
            local_day: "2027-01-01".into(),
            at_ms: 10,
            offset_minutes: 0,
        });
        assert!(runtime.ack_shown("p1"));
        assert!(runtime.take_pending("other").is_none());
        let first = runtime.take_pending("p1").unwrap();
        assert_eq!(first.id, "p1");
        assert!(runtime.take_pending("p1").is_none());
        assert!(runtime.take_pending_any().is_none());
        runtime.abandon();
        assert!(runtime.take_pending_any().is_none());
    }
}
