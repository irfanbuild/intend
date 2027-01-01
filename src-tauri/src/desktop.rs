use crate::clock;
use crate::error::{IntendError, Result};
use crate::flags::{
    clamp_strip_max_width, strip_masked_width, Flags, CHECKIN_EXTRA, STRIP_HEIGHT_MAX,
    STRIP_HEIGHT_MIN, STRIP_HINT_EXTRA, STRIP_MAX_WIDTH_MAX, STRIP_MAX_WIDTH_MIN,
};
use crate::session;
use crate::AppState;
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{TrayIconBuilder, TrayIconEvent};
use tauri::{
    AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, PhysicalPosition, WebviewUrl,
    WebviewWindow, WebviewWindowBuilder, WindowEvent,
};

const COMPANION_DEFAULT_X: f64 = 980.0;
const COMPANION_DEFAULT_Y: f64 = 72.0;
const COMPANION_VISIBLE_PX: i32 = 40;
const COMPANION_MIN_WIDTH: f64 = 90.0;
const CAPTURE_WIDTH: f64 = 636.0;
const CAPTURE_HEIGHT: f64 = 238.0;
const DAY_WIDTH: f64 = 888.0;
const DAY_HEIGHT: f64 = 750.0;
const PREFS_WIDTH: f64 = 560.0;
const PREFS_HEIGHT: f64 = 760.0;
const PALETTE_TOP_FRACTION: f64 = 0.40;

static CAPTURE_USER_MOVED: AtomicBool = AtomicBool::new(false);
static DAY_USER_MOVED: AtomicBool = AtomicBool::new(false);
static PREFS_USER_MOVED: AtomicBool = AtomicBool::new(false);
static CAPTURE_PLACING: AtomicBool = AtomicBool::new(false);
static DAY_PLACING: AtomicBool = AtomicBool::new(false);
static PREFS_PLACING: AtomicBool = AtomicBool::new(false);

pub struct FlushGate {
    acked: Mutex<HashSet<String>>,
    cv: Condvar,
}

impl FlushGate {
    pub fn new() -> Self {
        Self {
            acked: Mutex::new(HashSet::new()),
            cv: Condvar::new(),
        }
    }

    pub fn begin(&self) {
        self.acked.lock().expect("flush").clear();
    }

    pub fn begin_for(&self, label: &str) {
        self.acked.lock().expect("flush").remove(label);
    }

    pub fn ack(&self, label: &str) {
        self.acked.lock().expect("flush").insert(label.to_string());
        self.cv.notify_all();
    }

    pub fn wait(&self, expected: &[&str], timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        let mut acked = self.acked.lock().expect("flush");
        loop {
            if expected.iter().all(|label| acked.contains(*label)) {
                return true;
            }
            let now = Instant::now();
            if now >= deadline {
                return false;
            }
            let (guard, _) = self
                .cv
                .wait_timeout(acked, deadline.saturating_duration_since(now))
                .expect("flush");
            acked = guard;
        }
    }
}

/// Bumped by every show of the day window so a pending destroy can tell it was overtaken.
static DAY_GENERATION: AtomicU64 = AtomicU64::new(0);
/// Bumped by every show of Preferences so a pending destroy can tell it was overtaken.
static PREFS_GENERATION: AtomicU64 = AtomicU64::new(0);

pub struct MoveSave {
    gen: AtomicU64,
}

impl MoveSave {
    pub fn new() -> Self {
        Self {
            gen: AtomicU64::new(0),
        }
    }

    pub fn bump(&self) -> u64 {
        self.gen.fetch_add(1, Ordering::SeqCst) + 1
    }

    pub fn current(&self) -> u64 {
        self.gen.load(Ordering::SeqCst)
    }
}

pub fn apply_rollover_flags(flags: &mut Flags, today: &str) {
    if flags.skipped_day.as_deref() != Some(today) {
        flags.skipped_day = None;
    }
}

pub fn build_windows(app: &AppHandle) -> Result<()> {
    if app.get_webview_window("companion").is_none() {
        let flags = app.state::<AppState>().flags.lock().expect("flags").clone();
        let (start_width, start_height) = companion_size(&flags);
        let companion = apply_rounded_card_chrome(
            app,
            WebviewWindowBuilder::new(app, "companion", WebviewUrl::App("companion.html".into()))
                .initialization_script(boot_script(app))
                .title("Intend")
                .inner_size(start_width, start_height)
                .min_inner_size(COMPANION_MIN_WIDTH, STRIP_HEIGHT_MIN)
                .max_inner_size(
                    STRIP_MAX_WIDTH_MAX,
                    STRIP_HEIGHT_MAX + STRIP_HINT_EXTRA + CHECKIN_EXTRA,
                )
                .resizable(false)
                .decorations(false)
                .skip_taskbar(true)
                .visible(false)
                .focused(false),
        )
        .build()
        .map_err(window_err)?;
        apply_light_webkit(&companion);
        apply_companion_placement(app)?;
        apply_keep_above(app)?;
    }
    if app.get_webview_window("capture").is_none() {
        let capture = apply_rounded_card_chrome(
            app,
            WebviewWindowBuilder::new(app, "capture", WebviewUrl::App("capture.html".into()))
                .initialization_script(boot_script(app))
                .title("Intend")
                .inner_size(636.0, 238.0)
                .min_inner_size(480.0, 220.0)
                .resizable(true)
                .decorations(false)
                .visible(false)
                .focused(false)
                .always_on_top(false),
        )
        .build()
        .map_err(window_err)?;
        apply_light_webkit(&capture);
    }
    attach_window_handlers(app);
    Ok(())
}

fn attach_window_handlers(app: &AppHandle) {
    for label in ["companion", "capture"] {
        attach_one_window(app, label);
    }
}

fn attach_one_window(app: &AppHandle, label: &str) {
    if let Some(window) = app.get_webview_window(label) {
        let handle = app.clone();
        let name = label.to_string();
        window.on_window_event(move |event| match event {
            WindowEvent::CloseRequested { api, .. } => {
                api.prevent_close();
                if let Some(win) = handle.get_webview_window(&name) {
                    let _ = win.hide();
                }
            }
            WindowEvent::Focused(true) => {
                let _ = check_day_boundary(&handle);
            }
            WindowEvent::Moved(position) if name == "companion" => {
                remember_companion_position(&handle, *position);
            }
            WindowEvent::Moved(_) if name == "capture" => {
                if !CAPTURE_PLACING.load(Ordering::SeqCst) {
                    CAPTURE_USER_MOVED.store(true, Ordering::SeqCst);
                }
            }
            WindowEvent::Focused(false) if name == "capture" => {
                // The page flushes its draft, then asks to hide: nothing is dropped.
                if let Some(win) = handle.get_webview_window("capture") {
                    if win.is_visible().unwrap_or(false) {
                        let _ = handle.emit_to("capture", "intend://capture-blur", ());
                    }
                }
            }
            _ => {}
        });
    }
}

/// The day window is built on demand and destroyed when it closes, so a hidden
/// webview does not sit in memory all day. Capture and the strip stay warm.
fn build_day_window(app: &AppHandle) -> Result<WebviewWindow> {
    let day = apply_rounded_card_chrome(
        app,
        WebviewWindowBuilder::new(app, "day", WebviewUrl::App("day.html".into()))
            .initialization_script(boot_script(app))
            .title("Intend")
            .inner_size(888.0, 750.0)
            .min_inner_size(640.0, 520.0)
            .resizable(true)
            .decorations(false)
            .visible(false)
            .focused(false),
    )
    .build()
    .map_err(window_err)?;
    apply_light_webkit(&day);
    let handle = app.clone();
    day.on_window_event(move |event| match event {
        WindowEvent::CloseRequested { api, .. } => {
            api.prevent_close();
            destroy_after_flush(&handle, "day");
        }
        WindowEvent::Focused(true) => {
            let _ = check_day_boundary(&handle);
        }
        WindowEvent::Moved(_) if !DAY_PLACING.load(Ordering::SeqCst) => {
            DAY_USER_MOVED.store(true, Ordering::SeqCst);
        }
        _ => {}
    });
    Ok(day)
}

pub fn show_day(app: &AppHandle) -> Result<()> {
    DAY_GENERATION.fetch_add(1, Ordering::SeqCst);
    let day = match app.get_webview_window("day") {
        Some(day) => day,
        None => {
            DAY_USER_MOVED.store(false, Ordering::SeqCst);
            build_day_window(app)?
        }
    };
    place_unmoved_window(app, &day, DAY_WIDTH, DAY_HEIGHT)?;
    place_window_on_main(app, &day, DAY_WIDTH, DAY_HEIGHT)?;
    day.show().map_err(window_err)?;
    day.set_focus().map_err(window_err)?;
    let _ = app.emit("intend://changed", ());
    Ok(())
}

/// Preferences is built on demand and destroyed when it closes, like the day window.
fn build_preferences_window(app: &AppHandle) -> Result<WebviewWindow> {
    let prefs = apply_rounded_card_chrome(
        app,
        WebviewWindowBuilder::new(
            app,
            "preferences",
            WebviewUrl::App("preferences.html".into()),
        )
        .initialization_script(boot_script(app))
        .title("Intend")
        .inner_size(560.0, 760.0)
        .min_inner_size(480.0, 520.0)
        .resizable(true)
        .decorations(false)
        .visible(false)
        .focused(false),
    )
    .build()
    .map_err(window_err)?;
    apply_light_webkit(&prefs);
    let handle = app.clone();
    prefs.on_window_event(move |event| match event {
        WindowEvent::CloseRequested { api, .. } => {
            api.prevent_close();
            destroy_after_flush(&handle, "preferences");
        }
        WindowEvent::Focused(true) => {
            let _ = check_day_boundary(&handle);
        }
        WindowEvent::Moved(_) if !PREFS_PLACING.load(Ordering::SeqCst) => {
            PREFS_USER_MOVED.store(true, Ordering::SeqCst);
        }
        _ => {}
    });
    Ok(prefs)
}

pub fn ensure_preferences(app: &AppHandle) -> Result<()> {
    if app.get_webview_window("preferences").is_none() {
        build_preferences_window(app)?;
    }
    Ok(())
}

pub fn show_preferences(app: &AppHandle) -> Result<()> {
    PREFS_GENERATION.fetch_add(1, Ordering::SeqCst);
    if app.get_webview_window("preferences").is_none() {
        PREFS_USER_MOVED.store(false, Ordering::SeqCst);
    }
    ensure_preferences(app)?;
    let prefs = window(app, "preferences")?;
    place_unmoved_window(app, &prefs, PREFS_WIDTH, PREFS_HEIGHT)?;
    place_window_on_main(app, &prefs, PREFS_WIDTH, PREFS_HEIGHT)?;
    prefs.show().map_err(window_err)?;
    prefs.set_focus().map_err(window_err)?;
    let _ = app.emit("intend://changed", ());
    Ok(())
}

pub fn hide_preferences(app: &AppHandle) -> Result<()> {
    destroy_after_flush(app, "preferences");
    Ok(())
}

pub fn show_companion(app: &AppHandle) -> Result<()> {
    let companion = window(app, "companion")?;
    let flags = app.state::<AppState>().flags.lock().expect("flags").clone();
    let (default_width, height) = companion_window_size(app, &flags);
    let width = if flags.masked {
        default_width
    } else {
        companion
            .inner_size()
            .ok()
            .and_then(|size| {
                let scale = companion.scale_factor().unwrap_or(1.0);
                let logical = size.to_logical::<f64>(scale);
                (logical.width >= COMPANION_MIN_WIDTH).then_some(logical.width)
            })
            .unwrap_or(default_width)
    };
    let width = clamp_companion_width(&flags, width);
    resize_companion_keeping_left(app, &companion, width, height)?;
    apply_keep_above(app)?;
    companion.show().map_err(window_err)?;
    Ok(())
}

pub fn hide_companion(app: &AppHandle) -> Result<()> {
    if let Some(companion) = app.get_webview_window("companion") {
        companion.hide().map_err(window_err)?;
    }
    Ok(())
}

pub fn show_capture(app: &AppHandle) -> Result<()> {
    show_capture_with_startup_id(app, None)
}

fn show_capture_with_startup_id(app: &AppHandle, startup_id: Option<&str>) -> Result<()> {
    let _ = check_day_boundary(app);
    let capture = window(app, "capture")?;
    capture
        .set_size(LogicalSize::new(CAPTURE_WIDTH, CAPTURE_HEIGHT))
        .map_err(window_err)?;
    present_capture(app, &capture, startup_id)?;
    Ok(())
}

pub fn hide_capture(app: &AppHandle) -> Result<()> {
    CAPTURE_USER_MOVED.store(false, Ordering::SeqCst);
    if let Some(capture) = app.get_webview_window("capture") {
        capture.hide().map_err(window_err)?;
    }
    Ok(())
}

pub fn hide_day(app: &AppHandle) -> Result<()> {
    destroy_after_flush(app, "day");
    Ok(())
}

fn window_generation(label: &str) -> Option<&'static AtomicU64> {
    match label {
        "day" => Some(&DAY_GENERATION),
        "preferences" => Some(&PREFS_GENERATION),
        _ => None,
    }
}

/// Ask the page to save its drafts and destroy the window once it confirms.
/// A failed flush leaves the window open with its error showing, and a show of
/// the same window in the meantime cancels the destroy.
fn destroy_after_flush(app: &AppHandle, label: &'static str) {
    if app.get_webview_window(label).is_none() {
        return;
    }
    let Some(generation_counter) = window_generation(label) else {
        return;
    };
    let generation = generation_counter.load(Ordering::SeqCst);
    let handle = app.clone();
    std::thread::spawn(move || {
        let state = handle.state::<AppState>();
        // The page may still be loading and not listening yet, so ask again until it answers.
        let deadline = Instant::now() + Duration::from_secs(6);
        let mut flushed = false;
        while !flushed && Instant::now() < deadline {
            if generation_counter.load(Ordering::SeqCst) != generation {
                return;
            }
            state.day_flush.begin_for(label);
            let _ = handle.emit_to(label, "intend://flush", ());
            flushed = state.day_flush.wait(&[label], Duration::from_millis(500));
        }
        if !flushed {
            return;
        }
        let target = handle.clone();
        let _ = handle.run_on_main_thread(move || {
            if generation_counter.load(Ordering::SeqCst) != generation {
                return;
            }
            if let Some(window) = target.get_webview_window(label) {
                if label == "day" {
                    DAY_USER_MOVED.store(false, Ordering::SeqCst);
                } else if label == "preferences" {
                    PREFS_USER_MOVED.store(false, Ordering::SeqCst);
                }
                let _ = window.destroy();
            }
        });
    });
}

pub fn sync_windows(app: &AppHandle) -> Result<()> {
    let state = app.state::<AppState>();
    if rollover_if_needed(app)? {
        let _ = app.emit("intend://changed", ());
    }
    let snapshot = state.store.snapshot(None)?;
    let flags = state.flags.lock().expect("flags").clone();
    let today = clock::today();
    let skipped = flags.skipped_day.as_deref() == Some(today.as_str());
    let morning = snapshot.day.intention.is_none() && !skipped && !snapshot.day_closed;
    let show_strip = !snapshot.day_closed && !flags.companion_hidden && !morning;

    if morning {
        hide_companion(app)?;
    } else if show_strip {
        show_companion(app)?;
    } else {
        hide_companion(app)?;
    }
    apply_keep_above(app)?;
    state
        .checkin
        .set_content_ready(snapshot.strip_intention.is_some() && !snapshot.day_closed);
    crate::checkin::wake(app);
    Ok(())
}

pub fn handle_launch_mode(
    app: &AppHandle,
    capture: bool,
    preferences: bool,
    background: bool,
    startup_id: Option<&str>,
) -> Result<()> {
    rollover_if_needed(app)?;
    apply_saved_desktop_settings(app)?;
    if capture {
        show_capture_with_startup_id(app, startup_id)?;
        let state = app.state::<AppState>();
        let snapshot = state.store.snapshot(None)?;
        let flags = state.flags.lock().expect("flags").clone();
        if !snapshot.day_closed && !flags.companion_hidden && snapshot.day.intention.is_some() {
            show_companion(app)?;
        }
        return Ok(());
    }
    if preferences {
        show_preferences(app)?;
        sync_windows(app)?;
        return Ok(());
    }
    if background {
        return sync_windows(app);
    }
    show_day(app)?;
    sync_windows(app)
}

pub fn attach_menu_handler(app: &AppHandle) {
    app.on_menu_event(|app, event| match event.id.as_ref() {
        "strip-hide" => {
            toggle_companion(app);
        }
        "strip-preferences" => {
            let _ = show_preferences(app);
        }
        "strip-quit" => {
            quit_with_flush(app);
        }
        _ => {}
    });
}

pub fn popup_companion_menu(app: &AppHandle) -> Result<()> {
    let companion = window(app, "companion")?;
    let handle = app.clone();
    let target = companion.clone();
    app.run_on_main_thread(move || {
        let hide =
            match MenuItem::with_id(&handle, "strip-hide", "Hide companion", true, None::<&str>) {
                Ok(item) => item,
                Err(_) => return,
            };
        let prefs = match MenuItem::with_id(
            &handle,
            "strip-preferences",
            "Preferences",
            true,
            None::<&str>,
        ) {
            Ok(item) => item,
            Err(_) => return,
        };
        let quit = match MenuItem::with_id(&handle, "strip-quit", "Quit", true, None::<&str>) {
            Ok(item) => item,
            Err(_) => return,
        };
        if let Ok(menu) = Menu::with_items(&handle, &[&hide, &prefs, &quit]) {
            let _ = target.popup_menu(&menu);
        }
    })
    .map_err(window_err)?;
    Ok(())
}

pub fn setup_tray(app: &AppHandle) -> Result<bool> {
    let pause = MenuItem::with_id(app, "pause", "Pause or capture", true, None::<&str>)
        .map_err(window_err)?;
    let open =
        MenuItem::with_id(app, "open", "Open day", true, None::<&str>).map_err(window_err)?;
    let hide =
        MenuItem::with_id(app, "hide", "Show or hide", true, None::<&str>).map_err(window_err)?;
    let prefs = MenuItem::with_id(app, "preferences", "Preferences", true, None::<&str>)
        .map_err(window_err)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>).map_err(window_err)?;
    let menu = Menu::with_items(app, &[&pause, &open, &hide, &prefs, &quit]).map_err(window_err)?;

    let icon = app
        .default_window_icon()
        .cloned()
        .ok_or_else(|| IntendError::Message("Missing tray icon.".into()))?;

    let built = TrayIconBuilder::new()
        .icon(icon)
        .menu(&menu)
        .tooltip("Intend")
        .on_menu_event(|app, event| match event.id.as_ref() {
            "pause" => {
                let _ = show_capture(app);
            }
            "open" => {
                let _ = show_day(app);
            }
            "hide" => {
                toggle_companion(app);
            }
            "preferences" => {
                let _ = show_preferences(app);
            }
            "quit" => {
                quit_with_flush(app);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { .. } = event {
                let _ = show_day(tray.app_handle());
            }
        })
        .build(app);

    Ok(built.is_ok())
}

fn toggle_companion(app: &AppHandle) {
    let state = app.state::<AppState>();
    let hidden = {
        let mut flags = state.flags.lock().expect("flags");
        flags.companion_hidden = !flags.companion_hidden;
        let _ = state.flag_store.save(&flags);
        flags.companion_hidden
    };
    if hidden {
        let _ = hide_companion(app);
    } else {
        let _ = sync_windows(app);
    }
}

pub fn start_day_watch(app: AppHandle) {
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_secs(45));
        let _ = check_day_boundary(&app);
    });
}

pub fn check_day_boundary(app: &AppHandle) -> Result<bool> {
    let rolled = rollover_if_needed(app)?;
    if rolled {
        let _ = app.emit("intend://changed", ());
        sync_windows(app)?;
    }
    Ok(rolled)
}

fn rollover_if_needed(app: &AppHandle) -> Result<bool> {
    let state = app.state::<AppState>();
    let today = clock::today();
    let mut last = state.last_day.lock().expect("day");
    if *last == today {
        return Ok(false);
    }
    *last = today.clone();
    let mut flags = state.flags.lock().expect("flags");
    apply_rollover_flags(&mut flags, &today);
    let _ = state.flag_store.save(&flags);
    Ok(true)
}

fn wait_for_pending_writes(store: &crate::store::Store) {
    store.drain_writes(Duration::from_secs(3));
}

pub fn quit_with_flush(app: &AppHandle) {
    // A live check-in is dropped. Quitting mid check-in records nothing.
    if let Some(state) = app.try_state::<AppState>() {
        state.checkin.abandon();
    }
    let handle = app.clone();
    std::thread::spawn(move || {
        let state = handle.state::<AppState>();
        state.flush.begin();
        let _ = handle.emit("intend://flush", ());
        let mut expected = vec!["companion", "capture"];
        if handle.get_webview_window("day").is_some() {
            expected.push("day");
        }
        if handle.get_webview_window("preferences").is_some() {
            expected.push("preferences");
        }
        let _ = state.flush.wait(&expected, Duration::from_millis(800));
        wait_for_pending_writes(&state.store);
        handle.exit(0);
    });
}

pub fn wants_capture(args: &[String]) -> bool {
    args.iter().any(|arg| arg == "--capture")
}

pub fn wants_preferences(args: &[String]) -> bool {
    args.iter().any(|arg| arg == "--preferences")
}

pub fn wants_background(args: &[String]) -> bool {
    args.iter().any(|arg| arg == "--background")
}

const STARTUP_ID_FLAG: &str = "--startup-id";

fn nonempty_token(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

/// Token passed on argv, if a launcher included one. Empty values are ignored.
pub fn startup_id_from_args(args: &[String]) -> Option<String> {
    let mut index = 0;
    while index < args.len() {
        let arg = args[index].as_str();
        if let Some(value) = arg.strip_prefix("--startup-id=") {
            return nonempty_token(value);
        }
        if arg == STARTUP_ID_FLAG {
            return args.get(index + 1).and_then(|value| nonempty_token(value));
        }
        index += 1;
    }
    None
}

pub fn startup_id_from_env_values(
    desktop_startup_id: Option<&str>,
    xdg_activation_token: Option<&str>,
) -> Option<String> {
    desktop_startup_id
        .and_then(nonempty_token)
        .or_else(|| xdg_activation_token.and_then(nonempty_token))
}

/// Read a launch token from this process's env, then drop the vars so children
/// do not inherit a spent id.
pub fn take_startup_id_from_env() -> Option<String> {
    let id = startup_id_from_env_values(
        std::env::var("DESKTOP_STARTUP_ID").ok().as_deref(),
        std::env::var("XDG_ACTIVATION_TOKEN").ok().as_deref(),
    );
    std::env::remove_var("DESKTOP_STARTUP_ID");
    std::env::remove_var("XDG_ACTIVATION_TOKEN");
    id
}

/// Startup notification IDs may end in `_TIME` plus a millisecond timestamp.
/// Zero is GDK_CURRENT_TIME and is not usable for focus stealing prevention.
pub fn startup_timestamp(id: &str) -> Option<u32> {
    let marker = "_TIME";
    let index = id.rfind(marker)?;
    let timestamp = id[index + marker.len()..].parse().ok()?;
    (timestamp != 0).then_some(timestamp)
}

pub fn apply_saved_desktop_settings(app: &AppHandle) -> Result<()> {
    apply_companion_placement(app)?;
    apply_keep_above(app)?;
    Ok(())
}

pub fn apply_keep_above(app: &AppHandle) -> Result<()> {
    let flags = app.state::<AppState>().flags.lock().expect("flags").clone();
    if let Some(companion) = app.get_webview_window("companion") {
        let on = flags.keep_above && session::keep_above_supported();
        companion.set_always_on_top(on).map_err(window_err)?;
    }
    Ok(())
}

pub fn apply_companion_placement(app: &AppHandle) -> Result<()> {
    if !session::can_remember_position() {
        return Ok(());
    }
    let flags = app.state::<AppState>().flags.lock().expect("flags").clone();
    if let Some(companion) = app.get_webview_window("companion") {
        let (x, y) = restored_companion_position(&companion, &flags);
        companion
            .set_position(LogicalPosition::new(x, y))
            .map_err(window_err)?;
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MonitorRect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

fn overlap_px(a0: i32, a1: i32, b0: i32, b1: i32) -> i32 {
    (a1.min(b1) - a0.max(b0)).max(0)
}

pub fn strip_visible_on_monitor(
    px: i32,
    py: i32,
    width: i32,
    height: i32,
    monitor: MonitorRect,
) -> bool {
    let visible_w = overlap_px(px, px + width, monitor.x, monitor.x + monitor.width as i32);
    let visible_h = overlap_px(
        py,
        py + height,
        monitor.y,
        monitor.y + monitor.height as i32,
    );
    visible_w >= width.min(COMPANION_VISIBLE_PX) && visible_h >= height.min(COMPANION_VISIBLE_PX)
}

pub fn strip_visible_on_any_monitor(
    px: i32,
    py: i32,
    width: i32,
    height: i32,
    monitors: &[MonitorRect],
) -> bool {
    monitors
        .iter()
        .copied()
        .any(|monitor| strip_visible_on_monitor(px, py, width, height, monitor))
}

pub fn restored_companion_position_for(
    saved_x: Option<f64>,
    saved_y: Option<f64>,
    scale: f64,
    width: f64,
    height: f64,
    monitors: &[MonitorRect],
) -> (f64, f64) {
    match (saved_x, saved_y) {
        (Some(x), Some(y)) => {
            let px = (x * scale).round() as i32;
            let py = (y * scale).round() as i32;
            let pw = (width * scale).round() as i32;
            let ph = (height * scale).round() as i32;
            if strip_visible_on_any_monitor(px, py, pw, ph, monitors) {
                (x, y)
            } else {
                (COMPANION_DEFAULT_X, COMPANION_DEFAULT_Y)
            }
        }
        _ => (COMPANION_DEFAULT_X, COMPANION_DEFAULT_Y),
    }
}

fn restored_companion_position(companion: &WebviewWindow, flags: &Flags) -> (f64, f64) {
    let scale = companion.scale_factor().unwrap_or(1.0);
    let (fallback_w, fallback_h) = companion_size(flags);
    let (width, height) = companion
        .inner_size()
        .ok()
        .map(|size| {
            let logical = size.to_logical::<f64>(scale);
            (logical.width, logical.height)
        })
        .unwrap_or((fallback_w, fallback_h));
    let monitors = companion
        .available_monitors()
        .unwrap_or_default()
        .iter()
        .map(|monitor| {
            let origin = monitor.position();
            let size = monitor.size();
            MonitorRect {
                x: origin.x,
                y: origin.y,
                width: size.width,
                height: size.height,
            }
        })
        .collect::<Vec<_>>();
    restored_companion_position_for(
        flags.companion_x,
        flags.companion_y,
        scale,
        width,
        height,
        &monitors,
    )
}

fn present_capture(
    app: &AppHandle,
    capture: &WebviewWindow,
    startup_id: Option<&str>,
) -> Result<()> {
    let handle = app.clone();
    let target = capture.clone();
    let startup_id = startup_id.map(str::to_string);
    app.run_on_main_thread(move || {
        let visible = target.is_visible().unwrap_or(false);
        let skip_place = visible && CAPTURE_USER_MOVED.load(Ordering::SeqCst);
        if !skip_place {
            let _ = place_palette_window(
                &handle,
                &target,
                CAPTURE_WIDTH,
                CAPTURE_HEIGHT,
                &CAPTURE_PLACING,
            );
            if !visible {
                CAPTURE_USER_MOVED.store(false, Ordering::SeqCst);
            }
        }
        let _ = target.unminimize();
        #[cfg(target_os = "linux")]
        let present_time = prepare_capture_focus(&target, startup_id.as_deref());
        let _ = target.show();
        #[cfg(target_os = "linux")]
        {
            if let Ok(gtk_window) = target.gtk_window() {
                use gtk::prelude::*;
                if let Some(timestamp) = present_time {
                    gtk_window.present_with_time(timestamp);
                } else {
                    gtk_window.present();
                }
            }
        }
        #[cfg(not(target_os = "linux"))]
        let _ = startup_id;
        let _ = target.set_focus();
        let _ = handle.emit_to("capture", "intend://capture-shown", ());
        #[cfg(debug_assertions)]
        crate::measure::capture_shown();
    })
    .map_err(window_err)?;
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MonitorGeom {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub scale: f64,
}

fn monitor_scale(scale: f64) -> f64 {
    if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    }
}

/// Centre horizontally and sit the window centre at 40% of the monitor height.
/// Monitor origin and size are physical; the result is logical pixels.
pub fn palette_position_for(
    monitor: MonitorGeom,
    window_width: f64,
    window_height: f64,
) -> (f64, f64) {
    let scale = monitor_scale(monitor.scale);
    let origin_x = monitor.x as f64 / scale;
    let origin_y = monitor.y as f64 / scale;
    let monitor_w = monitor.width as f64 / scale;
    let monitor_h = monitor.height as f64 / scale;
    let x = origin_x + (monitor_w - window_width) / 2.0;
    let y = origin_y + monitor_h * PALETTE_TOP_FRACTION - window_height / 2.0;
    let max_x = origin_x + (monitor_w - window_width).max(0.0);
    let max_y = origin_y + (monitor_h - window_height).max(0.0);
    (x.clamp(origin_x, max_x), y.clamp(origin_y, max_y))
}

fn monitor_contains_physical(monitor: MonitorGeom, px: f64, py: f64) -> bool {
    let x = monitor.x as f64;
    let y = monitor.y as f64;
    px >= x && py >= y && px < x + monitor.width as f64 && py < y + monitor.height as f64
}

pub fn pick_placement_monitor(
    pointer: Option<(f64, f64)>,
    strip: Option<(f64, f64)>,
    monitors: &[MonitorGeom],
    primary: Option<MonitorGeom>,
) -> Option<MonitorGeom> {
    if let Some((px, py)) = pointer {
        if let Some(monitor) = monitors
            .iter()
            .copied()
            .find(|monitor| monitor_contains_physical(*monitor, px, py))
        {
            return Some(monitor);
        }
    }
    if let Some((px, py)) = strip {
        if let Some(monitor) = monitors
            .iter()
            .copied()
            .find(|monitor| monitor_contains_physical(*monitor, px, py))
        {
            return Some(monitor);
        }
    }
    primary.or_else(|| monitors.first().copied())
}

fn monitor_geom(monitor: &tauri::Monitor) -> MonitorGeom {
    let origin = monitor.position();
    let size = monitor.size();
    MonitorGeom {
        x: origin.x,
        y: origin.y,
        width: size.width,
        height: size.height,
        scale: monitor.scale_factor(),
    }
}

fn strip_physical_point(app: &AppHandle) -> Option<(f64, f64)> {
    let flags = app.state::<AppState>().flags.lock().expect("flags").clone();
    let companion = app.get_webview_window("companion");
    if let Some(companion) = companion.as_ref() {
        if companion.is_visible().unwrap_or(false) {
            if let Ok(position) = companion.outer_position() {
                return Some((position.x as f64, position.y as f64));
            }
        }
    }
    let (x, y) = (flags.companion_x?, flags.companion_y?);
    let scale = companion
        .as_ref()
        .and_then(|window| window.scale_factor().ok())
        .unwrap_or(1.0);
    Some((x * scale, y * scale))
}

fn place_palette_window(
    app: &AppHandle,
    window: &WebviewWindow,
    width: f64,
    height: f64,
    placing: &AtomicBool,
) -> Result<()> {
    if !session::can_remember_position() {
        return Ok(());
    }
    let monitors = app
        .available_monitors()
        .unwrap_or_default()
        .iter()
        .map(monitor_geom)
        .collect::<Vec<_>>();
    let pointer = app
        .cursor_position()
        .ok()
        .map(|position| (position.x, position.y));
    let primary = app
        .primary_monitor()
        .ok()
        .flatten()
        .as_ref()
        .map(monitor_geom);
    let Some(monitor) =
        pick_placement_monitor(pointer, strip_physical_point(app), &monitors, primary)
    else {
        return Ok(());
    };
    let (x, y) = palette_position_for(monitor, width, height);
    placing.store(true, Ordering::SeqCst);
    let result = window
        .set_position(LogicalPosition::new(x, y))
        .map_err(window_err);
    placing.store(false, Ordering::SeqCst);
    result
}

fn window_move_flags(label: &str) -> Option<(&'static AtomicBool, &'static AtomicBool)> {
    match label {
        "day" => Some((&DAY_USER_MOVED, &DAY_PLACING)),
        "preferences" => Some((&PREFS_USER_MOVED, &PREFS_PLACING)),
        "capture" => Some((&CAPTURE_USER_MOVED, &CAPTURE_PLACING)),
        _ => None,
    }
}

fn place_unmoved_window(
    app: &AppHandle,
    window: &WebviewWindow,
    width: f64,
    height: f64,
) -> Result<()> {
    let Some((user_moved, placing)) = window_move_flags(window.label()) else {
        return Ok(());
    };
    if user_moved.load(Ordering::SeqCst) {
        return Ok(());
    }
    if window.is_visible().unwrap_or(false) {
        if let Ok(position) = window.outer_position() {
            if position.x != 0 || position.y != 0 {
                return Ok(());
            }
        }
    }
    place_palette_window(app, window, width, height, placing)
}

fn place_window_on_main(
    app: &AppHandle,
    window: &WebviewWindow,
    width: f64,
    height: f64,
) -> Result<()> {
    let handle = app.clone();
    let target = window.clone();
    app.run_on_main_thread(move || {
        let Some((user_moved, placing)) = window_move_flags(target.label()) else {
            return;
        };
        if user_moved.load(Ordering::SeqCst) {
            return;
        }
        // Hidden windows report outer_position (0, 0); only trust that reading when visible.
        if target.is_visible().unwrap_or(false) {
            if let Ok(position) = target.outer_position() {
                if position.x != 0 || position.y != 0 {
                    return;
                }
            }
        }
        let _ = place_palette_window(&handle, &target, width, height, placing);
    })
    .map_err(window_err)?;
    Ok(())
}

fn remember_companion_position(app: &AppHandle, position: PhysicalPosition<i32>) {
    if !session::can_remember_position() {
        return;
    }
    let Some(companion) = app.get_webview_window("companion") else {
        return;
    };
    let scale = companion.scale_factor().unwrap_or(1.0);
    let logical = position.to_logical::<f64>(scale);
    let gen = app.state::<AppState>().move_save.bump();
    let handle = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(400));
        let state = handle.state::<AppState>();
        if state.move_save.current() != gen {
            return;
        }
        let mut flags = state.flags.lock().expect("flags");
        flags.companion_x = Some(logical.x);
        flags.companion_y = Some(logical.y);
        let _ = state.flag_store.save(&flags);
    });
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CompanionResizeAnchor {
    Skip,
    Saved { x: f64, y: f64 },
    Current(PhysicalPosition<i32>),
}

/// Hidden or never-configured windows report outer_position (0, 0) on tao.
/// Only trust that reading after the strip is visible.
pub fn companion_resize_anchor(
    visible: bool,
    outer: Option<PhysicalPosition<i32>>,
    saved_x: Option<f64>,
    saved_y: Option<f64>,
    remember_position: bool,
) -> CompanionResizeAnchor {
    if visible {
        if let Some(position) = outer {
            return CompanionResizeAnchor::Current(position);
        }
    }
    if remember_position {
        if let (Some(x), Some(y)) = (saved_x, saved_y) {
            return CompanionResizeAnchor::Saved { x, y };
        }
    }
    CompanionResizeAnchor::Skip
}

pub fn clamp_companion_width(flags: &Flags, width: f64) -> f64 {
    if flags.masked {
        return strip_masked_width(flags.strip_height);
    }
    let max = clamp_strip_max_width(flags.strip_max_width);
    let min = STRIP_MAX_WIDTH_MIN.min(max);
    width.clamp(min, max)
}

fn monitor_rects(companion: &WebviewWindow) -> Vec<MonitorRect> {
    companion
        .available_monitors()
        .unwrap_or_default()
        .iter()
        .map(|monitor| {
            let origin = monitor.position();
            let size = monitor.size();
            MonitorRect {
                x: origin.x,
                y: origin.y,
                width: size.width,
                height: size.height,
            }
        })
        .collect()
}

fn overlap_area(px: i32, py: i32, width: i32, height: i32, monitor: MonitorRect) -> i32 {
    let visible_w = overlap_px(px, px + width, monitor.x, monitor.x + monitor.width as i32);
    let visible_h = overlap_px(
        py,
        py + height,
        monitor.y,
        monitor.y + monitor.height as i32,
    );
    visible_w * visible_h
}

/// Keep the saved or current origin, and pull the strip back if the new size
/// would leave too little of it on a monitor.
pub fn clamp_companion_position_for(
    x: f64,
    y: f64,
    scale: f64,
    width: f64,
    height: f64,
    monitors: &[MonitorRect],
) -> (f64, f64) {
    if monitors.is_empty() {
        return (x, y);
    }
    let px = (x * scale).round() as i32;
    let py = (y * scale).round() as i32;
    let pw = (width * scale).round() as i32;
    let ph = (height * scale).round() as i32;
    if strip_visible_on_any_monitor(px, py, pw, ph, monitors) {
        return (x, y);
    }
    let monitor = monitors
        .iter()
        .copied()
        .max_by_key(|monitor| overlap_area(px, py, pw, ph, *monitor))
        .unwrap_or(monitors[0]);
    let max_x = monitor.x + monitor.width as i32 - pw;
    let max_y = monitor.y + monitor.height as i32 - ph;
    let cx = px.clamp(monitor.x, max_x.max(monitor.x));
    let cy = py.clamp(monitor.y, max_y.max(monitor.y));
    (cx as f64 / scale, cy as f64 / scale)
}

fn reclamp_companion_on_screen(
    app: &AppHandle,
    companion: &WebviewWindow,
    width: f64,
    height: f64,
) -> Result<()> {
    if !session::can_remember_position() {
        return Ok(());
    }
    let visible = companion.is_visible().unwrap_or(false);
    let scale = companion.scale_factor().unwrap_or(1.0);
    let flags = app.state::<AppState>().flags.lock().expect("flags").clone();
    let (x, y) = if visible {
        match companion.outer_position().ok() {
            Some(position) => {
                let logical = position.to_logical::<f64>(scale);
                (logical.x, logical.y)
            }
            None => match (flags.companion_x, flags.companion_y) {
                (Some(x), Some(y)) => (x, y),
                _ => return Ok(()),
            },
        }
    } else {
        match (flags.companion_x, flags.companion_y) {
            (Some(x), Some(y)) => (x, y),
            _ => return Ok(()),
        }
    };
    let monitors = monitor_rects(companion);
    let (cx, cy) = clamp_companion_position_for(x, y, scale, width, height, &monitors);
    if (cx, cy) != (x, y) {
        companion
            .set_position(LogicalPosition::new(cx, cy))
            .map_err(window_err)?;
        let state = app.state::<AppState>();
        let mut flags = state.flags.lock().expect("flags");
        flags.companion_x = Some(cx);
        flags.companion_y = Some(cy);
        let _ = state.flag_store.save(&flags);
    }
    Ok(())
}

pub fn resize_companion_keeping_left(
    app: &AppHandle,
    companion: &WebviewWindow,
    width: f64,
    height: f64,
) -> Result<()> {
    let visible = companion.is_visible().unwrap_or(false);
    let outer = if visible {
        companion.outer_position().ok()
    } else {
        None
    };
    let flags = app.state::<AppState>().flags.lock().expect("flags").clone();
    let width = clamp_companion_width(&flags, width);
    let anchor = companion_resize_anchor(
        visible,
        outer,
        flags.companion_x,
        flags.companion_y,
        session::can_remember_position(),
    );
    companion
        .set_size(LogicalSize::new(width, height))
        .map_err(window_err)?;
    match anchor {
        CompanionResizeAnchor::Current(position) => {
            let _ = companion.set_position(position);
        }
        CompanionResizeAnchor::Saved { x, y } => {
            let _ = companion.set_position(LogicalPosition::new(x, y));
        }
        CompanionResizeAnchor::Skip => {}
    }
    reclamp_companion_on_screen(app, companion, width, height)?;
    let target = companion.clone();
    app.run_on_main_thread(move || force_companion_size(&target, width, height))
        .map_err(window_err)?;
    Ok(())
}

pub fn apply_companion_strip_size(app: &AppHandle) -> Result<()> {
    let Some(companion) = app.get_webview_window("companion") else {
        return Ok(());
    };
    let flags = app.state::<AppState>().flags.lock().expect("flags").clone();
    let (fallback_width, height) = companion_window_size(app, &flags);
    let width = if flags.masked {
        fallback_width
    } else {
        companion
            .inner_size()
            .ok()
            .map(|size| {
                let scale = companion.scale_factor().unwrap_or(1.0);
                size.to_logical::<f64>(scale).width
            })
            .unwrap_or(fallback_width)
    };
    resize_companion_keeping_left(app, &companion, width, height)
}

pub fn companion_size(flags: &Flags) -> (f64, f64) {
    let strip_height = crate::flags::clamp_strip_height(flags.strip_height);
    let height = if flags.masked || flags.hint_shown {
        strip_height
    } else {
        strip_height + STRIP_HINT_EXTRA
    };
    if flags.masked {
        (strip_masked_width(strip_height), height)
    } else {
        let max = clamp_strip_max_width(flags.strip_max_width);
        (420.0_f64.min(max).max(STRIP_MAX_WIDTH_MIN.min(max)), height)
    }
}

pub fn companion_window_size(app: &AppHandle, flags: &Flags) -> (f64, f64) {
    let (width, mut height) = companion_size(flags);
    if app.state::<AppState>().checkin.showing() && !flags.masked {
        let strip_height = crate::flags::clamp_strip_height(flags.strip_height);
        height = strip_height + CHECKIN_EXTRA;
    }
    (width, height)
}

/// Drop unused WebKit caches and APIs on every webview. The shared context
/// uses the document-viewer cache model so a closed window does not keep pages.
fn apply_light_webkit(window: &WebviewWindow) {
    let _ = window.with_webview(|webview| {
        #[cfg(target_os = "linux")]
        lighten_webkit(&webview.inner());
        #[cfg(not(target_os = "linux"))]
        let _ = webview;
    });
}

#[cfg(target_os = "linux")]
fn lighten_webkit(view: &webkit2gtk::WebView) {
    use webkit2gtk::{CacheModel, SettingsExt, WebContextExt, WebViewExt};
    if let Some(context) = view.context() {
        context.set_cache_model(CacheModel::DocumentViewer);
    }
    if let Some(settings) = view.settings() {
        settings.set_enable_webgl(false);
        settings.set_enable_webaudio(false);
        settings.set_enable_page_cache(false);
    }
}

/// Same ARGB check and opaque paper fallback capture already uses, so rounded
/// cards never paint as a black hole when the compositor has no visual.
fn apply_rounded_card_chrome<'a>(
    app: &'a AppHandle,
    builder: WebviewWindowBuilder<'a, tauri::Wry, AppHandle>,
) -> WebviewWindowBuilder<'a, tauri::Wry, AppHandle> {
    if session::capture_transparency_enabled(session::rgba_visual_available()) {
        // Rounded card only: clear window and webview so square corners do not paint.
        builder
            .transparent(true)
            .background_color(tauri::window::Color(0, 0, 0, 0))
    } else {
        // No ARGB visual: keep an opaque paper window rather than a black hole.
        builder.background_color(paper_color_for_active_palette(app))
    }
}

pub fn paper_color_for(
    palette: &str,
    appearance: &str,
    prefers_dark: bool,
) -> tauri::window::Color {
    let dark = match crate::flags::normalize_appearance(appearance).as_str() {
        crate::flags::APPEARANCE_DARK => true,
        crate::flags::APPEARANCE_LIGHT => false,
        _ => prefers_dark,
    };
    match (crate::flags::normalize_palette(palette).as_str(), dark) {
        (crate::flags::PALETTE_ORIGINAL, true) => tauri::window::Color(26, 36, 32, 255),
        (crate::flags::PALETTE_MIST, true) => tauri::window::Color(30, 33, 38, 255),
        (_, true) => tauri::window::Color(27, 37, 51, 255),
        (crate::flags::PALETTE_ORIGINAL, false) => tauri::window::Color(255, 254, 250, 255),
        (crate::flags::PALETTE_MIST, false) => tauri::window::Color(253, 253, 254, 255),
        _ => tauri::window::Color(252, 253, 255, 255),
    }
}

fn prefers_dark_for_scheme(app: &AppHandle, scheme: &str) -> bool {
    #[cfg(target_os = "linux")]
    {
        let _ = app;
        scheme == crate::scheme::SCHEME_DARK
    }
    #[cfg(not(target_os = "linux"))]
    {
        if scheme == crate::scheme::SCHEME_DARK {
            return true;
        }
        if scheme == crate::scheme::SCHEME_LIGHT {
            return false;
        }
        for label in ["preferences", "day", "companion", "capture"] {
            if let Some(window) = app.get_webview_window(label) {
                if let Ok(theme) = window.theme() {
                    return theme == tauri::Theme::Dark;
                }
            }
        }
        false
    }
}

fn boot_script(app: &AppHandle) -> String {
    let flags = app.state::<AppState>().flags.lock().expect("flags").clone();
    let scheme = crate::scheme::cached_scheme();
    let palette = serde_json::to_string(&flags.palette).unwrap_or_else(|_| "\"blue\"".into());
    let appearance =
        serde_json::to_string(&flags.appearance).unwrap_or_else(|_| "\"system\"".into());
    let scheme = serde_json::to_string(&scheme).unwrap_or_else(|_| "\"\"".into());
    format!(
        "window.__intendBoot={{palette:{palette},appearance:{appearance},systemScheme:{scheme}}};"
    )
}

fn paper_color_for_active_palette(app: &AppHandle) -> tauri::window::Color {
    paper_color_for_scheme(app, &crate::scheme::cached_scheme())
}

fn paper_color_for_scheme(app: &AppHandle, scheme: &str) -> tauri::window::Color {
    let flags = app.state::<AppState>().flags.lock().expect("flags").clone();
    paper_color_for(
        &flags.palette,
        &flags.appearance,
        prefers_dark_for_scheme(app, scheme),
    )
}

pub fn apply_opaque_paper(app: &AppHandle) {
    apply_opaque_paper_for(app, &crate::scheme::cached_scheme());
}

pub fn apply_opaque_paper_for(app: &AppHandle, scheme: &str) {
    if session::capture_transparency_enabled(session::rgba_visual_available()) {
        return;
    }
    let color = paper_color_for_scheme(app, scheme);
    for label in ["companion", "capture", "day", "preferences"] {
        if let Some(window) = app.get_webview_window(label) {
            let _ = window.set_background_color(Some(color));
        }
    }
}

/// Apply a startup id when one exists, otherwise take a fresh X11 server time
/// so GNOME will honour present_with_time. Native Wayland keeps the old path.
#[cfg(target_os = "linux")]
fn prepare_capture_focus(target: &WebviewWindow, startup_id: Option<&str>) -> Option<u32> {
    let gtk_window = target.gtk_window().ok()?;
    use gtk::prelude::*;
    gtk_window.set_accept_focus(true);
    if let Some(id) = startup_id {
        gtk_window.set_startup_id(id);
    }
    if !gtk_window.is_realized() {
        gtk_window.realize();
    }
    let timestamp = startup_id
        .and_then(startup_timestamp)
        .or_else(|| x11_server_time(&gtk_window));
    if let Some(timestamp) = timestamp {
        set_x11_user_time(&gtk_window, timestamp);
    }
    timestamp
}

#[cfg(target_os = "linux")]
fn x11_capture_window(gtk_window: &gtk::ApplicationWindow) -> Option<gdkx11::X11Window> {
    use gtk::glib::prelude::*;
    use gtk::prelude::*;
    if !gtk_window.is_realized() {
        return None;
    }
    gtk_window.window()?.downcast::<gdkx11::X11Window>().ok()
}

#[cfg(target_os = "linux")]
fn x11_server_time(gtk_window: &gtk::ApplicationWindow) -> Option<u32> {
    use gtk::glib::prelude::*;
    let x11 = x11_capture_window(gtk_window)?;
    let gdk_window = x11.upcast_ref::<gtk::gdk::Window>();
    let mut events = gdk_window.events();
    events.insert(gtk::gdk::EventMask::PROPERTY_CHANGE_MASK);
    gdk_window.set_events(events);
    let timestamp = gdkx11::x11_get_server_time(&x11);
    (timestamp != 0).then_some(timestamp)
}

#[cfg(target_os = "linux")]
fn set_x11_user_time(gtk_window: &gtk::ApplicationWindow, timestamp: u32) {
    if let Some(x11) = x11_capture_window(gtk_window) {
        x11.set_user_time(timestamp);
    }
}

fn window(app: &AppHandle, label: &str) -> Result<WebviewWindow> {
    app.get_webview_window(label)
        .ok_or_else(|| IntendError::Message("A window is missing.".into()))
}

fn window_err(err: impl std::fmt::Display) -> IntendError {
    IntendError::Message(err.to_string())
}

pub fn force_companion_size(window: &WebviewWindow, width: f64, height: f64) {
    #[cfg(target_os = "linux")]
    {
        if let Ok(gtk_window) = window.gtk_window() {
            use gtk::prelude::*;
            // Keep the minimum at the design floor so the strip can shrink after the hint.
            gtk_window.set_size_request(COMPANION_MIN_WIDTH as i32, STRIP_HEIGHT_MIN as i32);
            gtk_window.resize(width.round() as i32, height.round() as i32);
        }
    }
    let _ = (window, width, height);
}

pub fn show_fatal(message: &str) {
    eprintln!("{message}");
    #[cfg(target_os = "linux")]
    {
        if gtk::init().is_ok() {
            use gtk::prelude::*;
            let dialog = gtk::MessageDialog::new(
                None::<&gtk::Window>,
                gtk::DialogFlags::MODAL,
                gtk::MessageType::Error,
                gtk::ButtonsType::Close,
                message,
            );
            dialog.run();
            unsafe {
                dialog.destroy();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flags::Flags;

    #[test]
    fn rollover_clears_skipped_day_and_keeps_hidden_strip() {
        let mut flags = Flags {
            hint_shown: true,
            companion_hidden: true,
            skipped_day: Some("2026-12-28".into()),
            ..Flags::default()
        };
        apply_rollover_flags(&mut flags, "2026-12-29");
        assert!(flags.companion_hidden);
        assert!(flags.skipped_day.is_none());
        assert!(flags.hint_shown);
    }

    #[test]
    fn rollover_keeps_skip_when_already_today() {
        let mut flags = Flags {
            hint_shown: false,
            companion_hidden: false,
            skipped_day: Some("2026-12-29".into()),
            ..Flags::default()
        };
        apply_rollover_flags(&mut flags, "2026-12-29");
        assert_eq!(flags.skipped_day.as_deref(), Some("2026-12-29"));
    }

    #[test]
    fn masked_strip_uses_the_compact_width() {
        let flags = Flags {
            masked: true,
            hint_shown: true,
            ..Flags::default()
        };
        assert_eq!(companion_size(&flags), (162.0, 48.0));
        let roomy = Flags {
            masked: true,
            hint_shown: true,
            strip_height: 60.0,
            ..Flags::default()
        };
        assert_eq!(companion_size(&roomy), (202.0, 60.0));
        let slim = Flags {
            hint_shown: true,
            strip_height: 36.0,
            strip_max_width: 400.0,
            ..Flags::default()
        };
        assert_eq!(companion_size(&slim), (400.0, 36.0));
    }

    #[test]
    fn hint_adds_its_own_strip_height() {
        let flags = Flags {
            hint_shown: false,
            strip_height: 48.0,
            ..Flags::default()
        };
        assert_eq!(companion_size(&flags).1, 96.0);
        let masked = Flags {
            masked: true,
            hint_shown: false,
            strip_height: 48.0,
            ..Flags::default()
        };
        assert_eq!(companion_size(&masked).1, 48.0);
    }

    #[test]
    fn slim_and_custom_heights_restore_when_the_strip_is_on_screen() {
        let monitors = [primary()];
        assert_eq!(
            restored_companion_position_for(Some(120.0), Some(80.0), 1.0, 420.0, 36.0, &monitors),
            (120.0, 80.0)
        );
        assert_eq!(
            restored_companion_position_for(Some(120.0), Some(80.0), 1.0, 420.0, 28.0, &monitors),
            (120.0, 80.0)
        );
        assert_eq!(
            restored_companion_position_for(Some(120.0), Some(80.0), 2.0, 420.0, 36.0, &monitors),
            (120.0, 80.0)
        );
        assert_eq!(
            restored_companion_position_for(Some(120.0), Some(80.0), 2.0, 420.0, 28.0, &monitors),
            (120.0, 80.0)
        );
        assert!(strip_visible_on_any_monitor(120, 80, 420, 36, &monitors));
        assert!(strip_visible_on_any_monitor(120, 80, 420, 28, &monitors));
    }

    fn primary() -> MonitorRect {
        MonitorRect {
            x: 0,
            y: 0,
            width: 1920,
            height: 1200,
        }
    }

    #[test]
    fn saved_position_on_a_monitor_is_restored() {
        let monitors = [primary()];
        assert_eq!(
            restored_companion_position_for(Some(120.0), Some(80.0), 1.0, 420.0, 60.0, &monitors),
            (120.0, 80.0)
        );
        assert!(strip_visible_on_any_monitor(120, 80, 420, 60, &monitors));
    }

    #[test]
    fn off_screen_saved_position_resets_to_the_default() {
        let monitors = [primary()];
        assert_eq!(
            restored_companion_position_for(Some(4000.0), Some(80.0), 1.0, 420.0, 60.0, &monitors),
            (COMPANION_DEFAULT_X, COMPANION_DEFAULT_Y)
        );
        assert_eq!(
            restored_companion_position_for(Some(-400.0), Some(10.0), 1.0, 420.0, 60.0, &monitors),
            (COMPANION_DEFAULT_X, COMPANION_DEFAULT_Y)
        );
        assert!(!strip_visible_on_any_monitor(4000, 80, 420, 60, &monitors));
    }

    #[test]
    fn a_sliver_of_the_strip_is_not_enough_to_restore() {
        let monitors = [primary()];
        assert_eq!(
            restored_companion_position_for(Some(1900.0), Some(80.0), 1.0, 420.0, 60.0, &monitors),
            (COMPANION_DEFAULT_X, COMPANION_DEFAULT_Y)
        );
        assert_eq!(
            restored_companion_position_for(Some(1880.0), Some(80.0), 1.0, 420.0, 60.0, &monitors),
            (1880.0, 80.0)
        );
    }

    #[test]
    fn scale_is_applied_before_the_off_screen_guard() {
        let monitors = [MonitorRect {
            x: 0,
            y: 0,
            width: 2400,
            height: 1500,
        }];
        assert_eq!(
            restored_companion_position_for(Some(980.0), Some(72.0), 1.25, 420.0, 60.0, &monitors),
            (980.0, 72.0)
        );
        assert_eq!(
            restored_companion_position_for(Some(2000.0), Some(72.0), 1.25, 420.0, 60.0, &monitors),
            (COMPANION_DEFAULT_X, COMPANION_DEFAULT_Y)
        );
    }

    #[test]
    fn missing_saved_position_uses_the_default() {
        assert_eq!(
            restored_companion_position_for(None, None, 1.0, 420.0, 60.0, &[primary()]),
            (COMPANION_DEFAULT_X, COMPANION_DEFAULT_Y)
        );
    }

    #[test]
    fn hidden_strip_resize_uses_saved_position_not_outer_zero() {
        assert_eq!(
            companion_resize_anchor(
                false,
                Some(PhysicalPosition::new(0, 0)),
                Some(120.0),
                Some(80.0),
                true
            ),
            CompanionResizeAnchor::Saved { x: 120.0, y: 80.0 }
        );
        assert_eq!(
            companion_resize_anchor(false, Some(PhysicalPosition::new(0, 0)), None, None, true),
            CompanionResizeAnchor::Skip
        );
        assert_eq!(
            companion_resize_anchor(
                false,
                Some(PhysicalPosition::new(40, 50)),
                Some(120.0),
                Some(80.0),
                false
            ),
            CompanionResizeAnchor::Skip
        );
    }

    #[test]
    fn grown_strip_is_pulled_back_onto_the_monitor() {
        let monitors = [primary()];
        assert_eq!(
            clamp_companion_position_for(120.0, 80.0, 1.0, 420.0, 60.0, &monitors),
            (120.0, 80.0)
        );
        assert_eq!(
            clamp_companion_position_for(1900.0, 1180.0, 1.0, 420.0, 80.0, &monitors),
            (1500.0, 1120.0)
        );
    }

    #[test]
    fn visible_strip_resize_keeps_the_current_outer_position() {
        assert_eq!(
            companion_resize_anchor(
                true,
                Some(PhysicalPosition::new(150, 90)),
                Some(120.0),
                Some(80.0),
                true
            ),
            CompanionResizeAnchor::Current(PhysicalPosition::new(150, 90))
        );
    }

    #[test]
    fn palette_centres_on_a_1_25_monitor_in_logical_pixels() {
        let monitor = MonitorGeom {
            x: 0,
            y: 0,
            width: 2400,
            height: 1500,
            scale: 1.25,
        };
        assert_eq!(palette_position_for(monitor, 636.0, 238.0), (642.0, 361.0));
        let second = MonitorGeom {
            x: 2400,
            y: 0,
            width: 2400,
            height: 1500,
            scale: 1.25,
        };
        assert_eq!(palette_position_for(second, 636.0, 238.0), (2562.0, 361.0));
    }

    #[test]
    fn placement_prefers_the_pointer_monitor_then_the_strip_then_primary() {
        let left = MonitorGeom {
            x: 0,
            y: 0,
            width: 1920,
            height: 1200,
            scale: 1.0,
        };
        let right = MonitorGeom {
            x: 1920,
            y: 0,
            width: 1920,
            height: 1200,
            scale: 1.0,
        };
        let monitors = [left, right];
        assert_eq!(
            pick_placement_monitor(
                Some((2000.0, 40.0)),
                Some((100.0, 80.0)),
                &monitors,
                Some(left)
            ),
            Some(right)
        );
        assert_eq!(
            pick_placement_monitor(None, Some((100.0, 80.0)), &monitors, Some(right)),
            Some(left)
        );
        assert_eq!(
            pick_placement_monitor(None, None, &monitors, Some(right)),
            Some(right)
        );
    }

    #[test]
    fn opaque_paper_follows_the_active_palette() {
        assert_eq!(
            paper_color_for("blue", "light", false),
            tauri::window::Color(252, 253, 255, 255)
        );
        assert_eq!(
            paper_color_for("mist", "light", false),
            tauri::window::Color(253, 253, 254, 255)
        );
        assert_eq!(
            paper_color_for("original", "light", false),
            tauri::window::Color(255, 254, 250, 255)
        );
        assert_eq!(
            paper_color_for("blue", "dark", false),
            tauri::window::Color(27, 37, 51, 255)
        );
        assert_eq!(
            paper_color_for("mist", "dark", false),
            tauri::window::Color(30, 33, 38, 255)
        );
        assert_eq!(
            paper_color_for("original", "dark", false),
            tauri::window::Color(26, 36, 32, 255)
        );
        assert_eq!(
            paper_color_for("blue", "system", true),
            tauri::window::Color(27, 37, 51, 255)
        );
        assert_eq!(
            paper_color_for("blue", "light", true),
            tauri::window::Color(252, 253, 255, 255)
        );
    }

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| (*value).to_string()).collect()
    }

    #[test]
    fn startup_id_parses_equals_and_separate_argv_forms() {
        assert_eq!(
            startup_id_from_args(&args(&["intend", "--capture", "--startup-id=abc_TIME12"])),
            Some("abc_TIME12".into())
        );
        assert_eq!(
            startup_id_from_args(&args(&["intend", "--startup-id", "token-1", "--capture"])),
            Some("token-1".into())
        );
        assert_eq!(startup_id_from_args(&args(&["intend", "--capture"])), None);
        assert_eq!(
            startup_id_from_args(&args(&["intend", "--startup-id="])),
            None
        );
        assert_eq!(
            startup_id_from_args(&args(&["intend", "--startup-id"])),
            None
        );
        assert!(wants_capture(&args(&[
            "intend",
            "--capture",
            "--startup-id=abc"
        ])));
    }

    #[test]
    fn env_prefers_desktop_startup_id_then_xdg_activation_token() {
        assert_eq!(
            startup_id_from_env_values(Some("desk"), Some("xdg")),
            Some("desk".into())
        );
        assert_eq!(
            startup_id_from_env_values(None, Some("xdg")),
            Some("xdg".into())
        );
        assert_eq!(startup_id_from_env_values(Some("  "), Some("")), None);
        assert_eq!(startup_id_from_env_values(None, None), None);
    }

    #[test]
    fn startup_timestamp_reads_the_time_suffix() {
        assert_eq!(startup_timestamp("host/intend/123_TIME456"), Some(456));
        assert_eq!(startup_timestamp("plain-token"), None);
        assert_eq!(startup_timestamp("host/intend/123_TIME0"), None);
        assert_eq!(startup_timestamp("host/intend/123_TIME"), None);
    }

    #[test]
    fn quit_barrier_waits_for_a_slow_writer_job() {
        use crate::store::Store;
        use std::sync::mpsc;
        use std::sync::Arc;
        let store = Arc::new(Store::open_in_memory().unwrap());
        let (started_tx, started_rx) = mpsc::channel();
        let worker = {
            let store = Arc::clone(&store);
            std::thread::spawn(move || {
                store
                    .run_serialized(move || {
                        let _ = started_tx.send(());
                        std::thread::sleep(Duration::from_millis(200));
                        Ok(())
                    })
                    .unwrap();
            })
        };
        started_rx.recv().unwrap();
        let start = Instant::now();
        wait_for_pending_writes(&store);
        assert!(start.elapsed() >= Duration::from_millis(150));
        worker.join().unwrap();
    }
}
