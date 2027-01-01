//! Check-in schedule: one sleeper thread, no busy polling.
//!
//! Fires only while today's intention is set, the strip is shown and not masked,
//! the master toggle is on, and local time is outside quiet hours. A due time
//! missed by more than ten minutes (suspend, idle) is skipped.

use crate::clock;
use crate::flags::{parse_hhmm, Flags};
use crate::AppState;
use chrono::{Local, Timelike};
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

pub const LATE_GRACE_MS: i64 = 10 * 60 * 1000;
pub const UI_TIMEOUT: Duration = Duration::from_secs(50);
const IDLE_WAIT: Duration = Duration::from_secs(45);

pub struct CheckinRuntime {
    inner: Mutex<CheckinInner>,
    cv: Condvar,
}

struct CheckinInner {
    due_ms: Option<i64>,
    showing: bool,
    finished: bool,
    answered: bool,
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
                generation: 0,
            }),
            cv: Condvar::new(),
        }
    }

    pub fn showing(&self) -> bool {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).showing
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

    pub fn mark_answered(&self) {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).answered = true;
    }

    fn set_showing(&self, showing: bool) {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).showing = showing;
    }
}

pub fn interval_ms(flags: &Flags) -> i64 {
    if let Ok(raw) = std::env::var("INTEND_CHECKIN_SECS") {
        if let Ok(secs) = raw.parse::<u64>() {
            if secs > 0 {
                return (secs as i64).saturating_mul(1000);
            }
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

pub fn start(app: AppHandle) {
    std::thread::Builder::new()
        .name("intend-checkin".into())
        .spawn(move || run_loop(app))
        .expect("check-in thread");
}

fn run_loop(app: AppHandle) {
    loop {
        let wait = plan_wait(&app);
        sleep_until(&app, wait);
        if should_fire(&app) {
            fire(&app);
            wait_for_finish(&app);
            schedule_from_now(&app);
        } else {
            refresh_due(&app);
        }
    }
}

fn plan_wait(app: &AppHandle) -> Duration {
    let state = app.state::<AppState>();
    let flags = state.flags.lock().expect("flags").clone();
    if !flags.check_in {
        return IDLE_WAIT;
    }
    if in_quiet_hours(local_minutes_now(), &flags.quiet_start, &flags.quiet_end) {
        return IDLE_WAIT;
    }
    let inner = state
        .checkin
        .inner
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if inner.showing {
        return IDLE_WAIT;
    }
    let now = clock::now_ms();
    match inner.due_ms {
        Some(due) if due > now => Duration::from_millis((due - now) as u64).min(IDLE_WAIT),
        Some(_) => Duration::from_millis(0),
        None => Duration::from_millis(0),
    }
}

fn sleep_until(app: &AppHandle, wait: Duration) {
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
    let state = app.state::<AppState>();
    if state.checkin.showing() {
        return false;
    }
    let flags = state.flags.lock().expect("flags").clone();
    if !eligible(&state, &flags) {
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

fn eligible(state: &AppState, flags: &Flags) -> bool {
    if !flags.check_in || flags.masked || flags.companion_hidden {
        return false;
    }
    let Ok(snapshot) = state.store.snapshot(None) else {
        return false;
    };
    snapshot.strip_intention.is_some() && !snapshot.day_closed
}

fn fire(app: &AppHandle) {
    let state = app.state::<AppState>();
    state.checkin.set_showing(true);
    {
        let mut inner = state
            .checkin
            .inner
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        inner.finished = false;
        inner.answered = false;
        inner.due_ms = None;
    }
    let clock = format_now_clock();
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        let _ = handle.emit_to(
            "companion",
            "intend://check-in",
            CheckInEvent { clock },
        );
        let _ = crate::desktop::apply_companion_strip_size(&handle);
    });
}

fn wait_for_finish(app: &AppHandle) {
    let state = app.state::<AppState>();
    let deadline = Instant::now() + UI_TIMEOUT;
    let mut inner = state
        .checkin
        .inner
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    while !inner.finished && Instant::now() < deadline {
        let remaining = deadline.saturating_duration_since(Instant::now());
        let (next, _) = state
            .checkin
            .cv
            .wait_timeout(inner, remaining)
            .unwrap_or_else(|e| e.into_inner());
        inner = next;
    }
    let timed_out = !inner.finished;
    let answered = inner.answered;
    inner.showing = false;
    inner.finished = false;
    inner.answered = false;
    drop(inner);
    if timed_out {
        if !answered {
            let _ = app.state::<AppState>().store.record_check_in("later");
        }
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || {
            let _ = handle.emit_to("companion", "intend://check-in-end", ());
            let _ = crate::desktop::apply_companion_strip_size(&handle);
        });
    }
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
    let mut inner = state
        .checkin
        .inner
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if inner.showing {
        return;
    }
    match inner.due_ms {
        Some(due) if is_late(now, due) => {
            inner.due_ms = Some(next_due_from(now, interval));
        }
        None => {
            inner.due_ms = Some(next_due_from(now, interval));
        }
        _ => {}
    }
}

fn format_now_clock() -> String {
    let now = Local::now();
    format!("{:02}:{:02}", now.hour(), now.minute())
}

#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct CheckInEvent {
    clock: String,
}

pub fn wake(app: &AppHandle) {
    if let Some(state) = app.try_state::<AppState>() {
        if state.checkin.showing() {
            let flags = state.flags.lock().expect("flags").clone();
            if !eligible(&state, &flags) {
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
}
