use crate::clock;
use crate::error::{IntendError, Result};
use crate::flags::{
    clamp_strip_height, clamp_strip_max_width, normalize_appearance, normalize_palette,
    DesktopStatus, Flags,
};
use crate::store::{CheckIn, DayView, Draft, Snapshot, Thought};
use crate::AppState;
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};

fn emit_changed(app: &AppHandle) {
    let _ = app.emit("intend://changed", ());
}

/// Run window work on the GTK main thread and wait for its result.
fn on_main<T, F>(app: &AppHandle, task: F) -> Result<T>
where
    T: Send + 'static,
    F: FnOnce(&AppHandle) -> Result<T> + Send + 'static,
{
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    let handle = app.clone();
    app.run_on_main_thread(move || {
        let _ = tx.send(task(&handle));
    })
    .map_err(|err| IntendError::Message(err.to_string()))?;
    rx.recv()
        .map_err(|_| IntendError::Message("A window is missing.".into()))?
}

fn emit_changed_on_main(app: &AppHandle) {
    if let Err(err) = on_main(app, |app| {
        emit_changed(app);
        Ok(())
    }) {
        eprintln!("intend: main-thread notify failed: {err}");
    }
}

fn emit_changed_and_sync_windows(app: &AppHandle) {
    if let Err(err) = on_main(app, |app| {
        emit_changed(app);
        crate::desktop::sync_windows(app)
    }) {
        eprintln!("intend: main-thread window sync failed: {err}");
    }
}

#[tauri::command(async)]
pub fn get_snapshot(state: State<AppState>, day: Option<String>) -> Result<Snapshot> {
    state.store.snapshot(day.as_deref())
}

#[tauri::command(async)]
pub fn get_day(state: State<AppState>, day: String) -> Result<DayView> {
    state.store.day_view(&day)
}

#[tauri::command(async)]
pub fn save_draft(
    app: AppHandle,
    state: State<AppState>,
    surface: String,
    local_day: Option<String>,
    body: String,
    id: Option<String>,
) -> Result<Option<Draft>> {
    let draft = state
        .store
        .save_draft(&surface, local_day.as_deref(), &body, id.as_deref())?;
    emit_changed_on_main(&app);
    Ok(draft)
}

#[tauri::command(async)]
pub fn discard_draft(
    app: AppHandle,
    state: State<AppState>,
    surface: String,
    id: Option<String>,
) -> Result<()> {
    state.store.discard_draft(&surface, id.as_deref())?;
    emit_changed_on_main(&app);
    Ok(())
}

#[tauri::command(async)]
pub fn commit_thought(
    app: AppHandle,
    state: State<AppState>,
    id: String,
    body: String,
    day: Option<String>,
) -> Result<Thought> {
    let thought = state.store.commit_thought(&id, &body, day.as_deref())?;
    emit_changed_on_main(&app);
    Ok(thought)
}

#[tauri::command(async)]
pub fn set_intention(
    app: AppHandle,
    state: State<AppState>,
    day: String,
    intention: String,
) -> Result<DayView> {
    let view = state.store.set_intention(&day, &intention)?;
    if day == clock::today() {
        {
            let mut flags = state.flags.lock().expect("flags");
            flags.skipped_day = None;
            flags.companion_hidden = false;
            let _ = state.flag_store.save(&flags);
        }
        emit_changed_and_sync_windows(&app);
        crate::checkin::cache_content(&app);
        crate::checkin::wake(&app);
    } else {
        emit_changed_on_main(&app);
    }
    Ok(view)
}

#[tauri::command(async)]
pub fn save_reflection(
    app: AppHandle,
    state: State<AppState>,
    day: String,
    reflection: String,
) -> Result<DayView> {
    let view = state.store.set_reflection(&day, Some(&reflection))?;
    emit_changed_on_main(&app);
    Ok(view)
}

#[tauri::command(async)]
pub fn close_day(
    app: AppHandle,
    state: State<AppState>,
    day: String,
    reflection: Option<String>,
) -> Result<DayView> {
    let view = state.store.close_day(&day, reflection.as_deref())?;
    emit_changed_and_sync_windows(&app);
    crate::checkin::cache_content(&app);
    crate::checkin::wake(&app);
    Ok(view)
}

#[tauri::command(async)]
pub fn reopen_day(app: AppHandle, state: State<AppState>, day: String) -> Result<DayView> {
    let view = state.store.reopen_day(&day)?;
    if day == clock::today() {
        let mut flags = state.flags.lock().expect("flags");
        flags.companion_hidden = false;
        let _ = state.flag_store.save(&flags);
    }
    emit_changed_and_sync_windows(&app);
    crate::checkin::cache_content(&app);
    crate::checkin::wake(&app);
    Ok(view)
}

#[tauri::command(async)]
pub fn delete_thought(app: AppHandle, state: State<AppState>, id: String) -> Result<()> {
    state.store.delete_thought(&id)?;
    emit_changed_on_main(&app);
    Ok(())
}

#[tauri::command(async)]
pub fn delete_day(app: AppHandle, state: State<AppState>, day: String) -> Result<()> {
    state.store.delete_day(&day)?;
    emit_changed_and_sync_windows(&app);
    crate::checkin::cache_content(&app);
    crate::checkin::wake(&app);
    Ok(())
}

#[tauri::command]
pub fn skip_morning(app: AppHandle, state: State<AppState>) -> Result<()> {
    {
        let mut flags = state.flags.lock().expect("flags");
        flags.skipped_day = Some(clock::today());
        flags.companion_hidden = false;
        state.flag_store.save(&flags)?;
    }
    emit_changed(&app);
    crate::desktop::show_companion(&app)?;
    crate::desktop::hide_day(&app)?;
    crate::checkin::wake(&app);
    Ok(())
}

#[tauri::command]
pub fn open_day(app: AppHandle) -> Result<()> {
    crate::desktop::show_day(&app)
}

#[tauri::command]
pub fn open_capture(app: AppHandle) -> Result<()> {
    crate::desktop::show_capture(&app)
}

#[tauri::command]
pub fn hide_capture(app: AppHandle) -> Result<()> {
    crate::desktop::hide_capture(&app)
}

#[tauri::command]
pub fn hide_companion(app: AppHandle, state: State<AppState>) -> Result<()> {
    {
        let mut flags = state.flags.lock().expect("flags");
        flags.companion_hidden = true;
        state.flag_store.save(&flags)?;
    }
    crate::desktop::hide_companion(&app)?;
    crate::checkin::wake(&app);
    Ok(())
}

#[tauri::command]
pub fn show_companion(app: AppHandle, state: State<AppState>) -> Result<()> {
    {
        let mut flags = state.flags.lock().expect("flags");
        flags.companion_hidden = false;
        state.flag_store.save(&flags)?;
    }
    crate::desktop::sync_windows(&app)?;
    crate::checkin::wake(&app);
    Ok(())
}

#[tauri::command]
pub fn hide_day(app: AppHandle) -> Result<()> {
    crate::desktop::hide_day(&app)
}

#[tauri::command]
pub fn quit_app(app: AppHandle) -> Result<()> {
    crate::desktop::quit_with_flush(&app);
    Ok(())
}

#[tauri::command]
pub fn flush_ack(window: WebviewWindow, state: State<AppState>) -> Result<()> {
    state.flush.ack(window.label());
    state.day_flush.ack(window.label());
    Ok(())
}

#[tauri::command]
pub fn get_flags(state: State<AppState>) -> Flags {
    ui_flags(state.flags.lock().expect("flags").clone())
}

fn ui_flags(mut flags: Flags) -> Flags {
    flags.system_scheme = crate::scheme::cached_scheme();
    flags
}

#[tauri::command(async)]
pub fn mark_hint_shown(app: AppHandle, state: State<AppState>) -> Result<()> {
    let mut flags = state.flags.lock().expect("flags");
    flags.hint_shown = true;
    state.flag_store.save(&flags)?;
    drop(flags);
    emit_changed_on_main(&app);
    Ok(())
}

#[tauri::command]
pub fn set_capture_size(app: AppHandle, width: f64, height: f64) -> Result<()> {
    if let Some(capture) = app.get_webview_window("capture") {
        capture
            .set_size(tauri::Size::Logical(tauri::LogicalSize { width, height }))
            .map_err(|e| crate::error::IntendError::Message(e.to_string()))?;
    }
    Ok(())
}

#[tauri::command]
pub fn set_companion_size(app: AppHandle, width: f64, height: f64) -> Result<()> {
    if let Some(companion) = app.get_webview_window("companion") {
        let flags = app.state::<AppState>().flags.lock().expect("flags").clone();
        let (_, expected_height) = crate::desktop::companion_window_size(&app, &flags);
        let _ = height;
        crate::desktop::resize_companion_keeping_left(&app, &companion, width, expected_height)?;
    }
    Ok(())
}

#[tauri::command]
pub fn set_strip_size(
    app: AppHandle,
    state: State<AppState>,
    height: f64,
    max_width: f64,
) -> Result<Flags> {
    let flags = {
        let mut flags = state.flags.lock().expect("flags");
        flags.strip_height = clamp_strip_height(height);
        flags.strip_max_width = clamp_strip_max_width(max_width);
        state.flag_store.save(&flags)?;
        ui_flags(flags.clone())
    };
    emit_changed(&app);
    crate::desktop::apply_companion_strip_size(&app)?;
    Ok(flags)
}

#[tauri::command]
pub fn open_preferences(app: AppHandle) -> Result<()> {
    crate::desktop::show_preferences(&app)
}

#[tauri::command]
pub fn hide_preferences(app: AppHandle) -> Result<()> {
    crate::desktop::hide_preferences(&app)
}

#[tauri::command]
pub fn get_desktop_status(app: AppHandle) -> DesktopStatus {
    let shown =
        |path: tauri::Result<std::path::PathBuf>| path.ok().map(|p| p.display().to_string());
    DesktopStatus {
        notes_folder: shown(app.path().document_dir().map(|dir| dir.join("Intend"))),
        data_folder: shown(app.path().app_local_data_dir()),
        wayland: crate::session::is_wayland(),
        keep_above_supported: crate::session::keep_above_supported(),
        shortcut_bound: crate::shortcut::capture_shortcut_bound(),
        capture_command: "intend --capture".into(),
        shortcut_setup: crate::shortcut::shortcut_setup().into(),
    }
}

#[tauri::command]
pub fn setup_capture_shortcut(app: AppHandle) -> Result<DesktopStatus> {
    crate::shortcut::setup_capture_shortcut()?;
    Ok(get_desktop_status(app))
}

#[tauri::command]
pub fn popup_companion_menu(app: AppHandle) -> Result<()> {
    crate::desktop::popup_companion_menu(&app)
}

#[tauri::command]
pub fn set_palette(app: AppHandle, state: State<AppState>, palette: String) -> Result<Flags> {
    let flags = {
        let mut flags = state.flags.lock().expect("flags");
        flags.palette = normalize_palette(&palette);
        state.flag_store.save(&flags)?;
        ui_flags(flags.clone())
    };
    emit_changed(&app);
    crate::desktop::apply_opaque_paper(&app);
    Ok(flags)
}

#[tauri::command]
pub fn set_appearance(app: AppHandle, state: State<AppState>, appearance: String) -> Result<Flags> {
    let flags = {
        let mut flags = state.flags.lock().expect("flags");
        flags.appearance = normalize_appearance(&appearance);
        state.flag_store.save(&flags)?;
        ui_flags(flags.clone())
    };
    emit_changed(&app);
    crate::desktop::apply_opaque_paper(&app);
    Ok(flags)
}

#[tauri::command]
pub fn set_masked(app: AppHandle, state: State<AppState>, masked: bool) -> Result<Flags> {
    let flags = {
        let mut flags = state.flags.lock().expect("flags");
        flags.masked = masked;
        state.flag_store.save(&flags)?;
        ui_flags(flags.clone())
    };
    emit_changed(&app);
    crate::desktop::sync_windows(&app)?;
    crate::checkin::wake(&app);
    Ok(flags)
}

#[tauri::command]
pub fn set_keep_above(app: AppHandle, state: State<AppState>, keep_above: bool) -> Result<Flags> {
    let flags = {
        let mut flags = state.flags.lock().expect("flags");
        flags.keep_above = keep_above;
        state.flag_store.save(&flags)?;
        ui_flags(flags.clone())
    };
    emit_changed(&app);
    crate::desktop::apply_keep_above(&app)?;
    Ok(flags)
}

#[tauri::command]
pub fn set_launch_at_login(
    app: AppHandle,
    state: State<AppState>,
    launch_at_login: bool,
) -> Result<Flags> {
    crate::autostart::apply(launch_at_login)?;
    let flags = {
        let mut flags = state.flags.lock().expect("flags");
        flags.launch_at_login = launch_at_login;
        state.flag_store.save(&flags)?;
        ui_flags(flags.clone())
    };
    emit_changed(&app);
    Ok(flags)
}

#[tauri::command]
pub fn check_in_shown(state: State<AppState>, id: String) -> Result<()> {
    if state.checkin.ack_shown(&id) {
        Ok(())
    } else {
        Err(IntendError::Message("No check-in is waiting.".into()))
    }
}

#[tauri::command(async)]
pub fn record_check_in(
    app: AppHandle,
    state: State<AppState>,
    id: String,
    answer: String,
) -> Result<CheckIn> {
    let prompt = state
        .checkin
        .take_pending(&id)
        .ok_or_else(|| IntendError::Message("No check-in is waiting.".into()))?;
    match state.store.record_check_in(
        &prompt.id,
        &prompt.local_day,
        prompt.at_ms,
        prompt.offset_minutes,
        &answer,
    ) {
        Ok(check_in) => {
            emit_changed_on_main(&app);
            Ok(check_in)
        }
        Err(err) => {
            state.checkin.restore_pending(prompt);
            Err(err)
        }
    }
}

#[tauri::command(async)]
pub fn attach_check_in_note(
    app: AppHandle,
    state: State<AppState>,
    id: String,
    note: Option<String>,
) -> Result<CheckIn> {
    let check_in = state.store.attach_check_in_note(&id, note.as_deref())?;
    emit_changed_on_main(&app);
    Ok(check_in)
}

#[tauri::command]
pub fn finish_check_in(app: AppHandle, state: State<AppState>) -> Result<()> {
    state.checkin.finish();
    crate::desktop::apply_companion_strip_size(&app)?;
    Ok(())
}

#[tauri::command]
pub fn set_check_in(app: AppHandle, state: State<AppState>, check_in: bool) -> Result<Flags> {
    let flags = {
        let mut flags = state.flags.lock().expect("flags");
        flags.check_in = check_in;
        state.flag_store.save(&flags)?;
        ui_flags(flags.clone())
    };
    emit_changed(&app);
    crate::checkin::wake(&app);
    Ok(flags)
}

#[tauri::command]
pub fn set_check_in_every(app: AppHandle, state: State<AppState>, every: u32) -> Result<Flags> {
    let flags = {
        let mut flags = state.flags.lock().expect("flags");
        flags.check_in_every = crate::flags::normalize_check_in_every(every);
        state.flag_store.save(&flags)?;
        ui_flags(flags.clone())
    };
    emit_changed(&app);
    state
        .checkin
        .reschedule_from_now(crate::checkin::interval_ms(&flags));
    Ok(flags)
}

#[tauri::command]
pub fn set_quiet_hours(
    app: AppHandle,
    state: State<AppState>,
    start: String,
    end: String,
) -> Result<Flags> {
    let flags = {
        let mut flags = state.flags.lock().expect("flags");
        flags.quiet_start = crate::flags::normalize_hhmm(&start, crate::flags::QUIET_START_DEFAULT);
        flags.quiet_end = crate::flags::normalize_hhmm(&end, crate::flags::QUIET_END_DEFAULT);
        state.flag_store.save(&flags)?;
        ui_flags(flags.clone())
    };
    emit_changed(&app);
    crate::checkin::wake(&app);
    Ok(flags)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desktop::FlushGate;
    use crate::store::Store;
    use std::sync::{Arc, Barrier};
    use std::thread;
    use std::time::Duration;

    #[test]
    fn draft_save_then_commit_on_worker_threads_keeps_one_thought() {
        let store = Arc::new(Store::open_in_memory().unwrap());
        let saver = Arc::clone(&store);
        let draft = thread::spawn(move || {
            saver
                .save_draft("capture", None, "A pause", None)
                .unwrap()
                .unwrap()
        })
        .join()
        .unwrap();

        let committer = Arc::clone(&store);
        let id = draft.id.clone();
        let thought =
            thread::spawn(move || committer.commit_thought(&id, "A pause", None).unwrap())
                .join()
                .unwrap();

        assert_eq!(thought.id, draft.id);
        let view = store.day_view(&clock::today()).unwrap();
        assert_eq!(view.thoughts, vec![thought]);
        assert!(view.capture_draft.is_none());
    }

    #[test]
    fn rapid_concurrent_draft_saves_leave_one_draft() {
        let store = Arc::new(Store::open_in_memory().unwrap());
        let workers = 4;
        let barrier = Arc::new(Barrier::new(workers));
        let handles: Vec<_> = (0..workers)
            .map(|worker| {
                let store = Arc::clone(&store);
                let barrier = Arc::clone(&barrier);
                thread::spawn(move || {
                    barrier.wait();
                    for step in 0..20 {
                        let body = format!("worker {worker} step {step}");
                        let draft = store
                            .save_draft("capture", None, &body, None)
                            .unwrap()
                            .unwrap();
                        assert_eq!(draft.body, body);
                    }
                })
            })
            .collect();
        for handle in handles {
            handle.join().unwrap();
        }
        let view = store.day_view(&clock::today()).unwrap();
        let draft = view.capture_draft.unwrap();
        assert!(draft.body.starts_with("worker "));
        let snap = store.snapshot(None).unwrap();
        assert_eq!(snap.day.capture_draft.map(|d| d.id), Some(draft.id));
    }

    #[test]
    fn flush_on_quit_waits_for_the_draft_save_before_ack() {
        let store = Arc::new(Store::open_in_memory().unwrap());
        let gate = Arc::new(FlushGate::new());
        gate.ack("capture");
        gate.begin();
        assert!(!gate.wait(&["capture"], Duration::from_millis(20)));

        let saver = Arc::clone(&store);
        let acker = Arc::clone(&gate);
        let writer = thread::spawn(move || {
            saver
                .save_draft("capture", None, "Last words", None)
                .unwrap();
            acker.ack("capture");
        });
        assert!(gate.wait(&["capture"], Duration::from_secs(2)));
        writer.join().unwrap();

        let draft = store
            .day_view(&clock::today())
            .unwrap()
            .capture_draft
            .unwrap();
        assert_eq!(draft.body, "Last words");
    }
}
