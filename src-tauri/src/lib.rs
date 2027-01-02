mod autostart;
mod checkin;
mod clock;
mod commands;
mod desktop;
mod error;
mod flags;
#[cfg(debug_assertions)]
mod measure;
mod mirror;
mod privacy;
mod scheme;
mod session;
mod shortcut;
mod store;

use desktop::{FlushGate, MoveSave};
use flags::{FlagStore, Flags};
use std::sync::{Arc, Mutex, OnceLock};
use store::Store;
use tauri::{Manager, RunEvent};

pub struct AppState {
    pub store: Store,
    pub flags: Arc<Mutex<Flags>>,
    pub flag_store: Arc<FlagStore>,
    pub last_day: Mutex<String>,
    pub flush: FlushGate,
    pub day_flush: FlushGate,
    pub move_save: MoveSave,
    pub checkin: checkin::CheckinRuntime,
}

pub fn prepare_display_backend() {
    session::apply_x11_backend_if_needed();
}

fn install_async_runtime() {
    static RUNTIME: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    let runtime = RUNTIME.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .expect("tokio runtime")
    });
    tauri::async_runtime::set(runtime.handle().clone());
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    install_async_runtime();
    // Read and clear launch tokens before any child process can inherit them.
    let env_startup_id = desktop::take_startup_id_from_env();
    let args = std::env::args().collect::<Vec<_>>();
    let capture_on_start = desktop::wants_capture(&args);
    let preferences_on_start = desktop::wants_preferences(&args);
    let background_on_start = desktop::wants_background(&args);
    let startup_id_on_start = desktop::startup_id_from_args(&args).or(env_startup_id);

    let builder =
        tauri::Builder::default().plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            let capture = desktop::wants_capture(&argv);
            let preferences = desktop::wants_preferences(&argv);
            let background = desktop::wants_background(&argv);
            // The running instance must not reuse its own env; that token is stale.
            let startup_id = desktop::startup_id_from_args(&argv);
            let _ = desktop::handle_launch_mode(
                app,
                capture,
                preferences,
                background,
                startup_id.as_deref(),
            );
        }));

    #[cfg(not(target_os = "linux"))]
    let builder = builder.plugin(
        tauri_plugin_global_shortcut::Builder::new()
            .with_handler(|app, _shortcut, event| {
                if event.state() == tauri_plugin_global_shortcut::ShortcutState::Pressed {
                    let _ = desktop::show_capture(app);
                }
            })
            .build(),
    );

    builder
        .setup(move |app| {
            let dir = match app.path().app_local_data_dir() {
                Ok(dir) => dir,
                Err(_) => {
                    desktop::show_fatal("Intend could not find its data folder.");
                    std::process::exit(1);
                }
            };
            if std::fs::create_dir_all(&dir).is_err() || privacy::restrict_dir(&dir).is_err() {
                desktop::show_fatal("Intend could not open its data folder.");
                std::process::exit(1);
            }
            let mut store = match Store::open(&dir.join("intend.sqlite3")) {
                Ok(store) => store,
                Err(err) => {
                    desktop::show_fatal(&err.to_string());
                    std::process::exit(1);
                }
            };
            if let Ok(documents) = app.path().document_dir() {
                store = store.with_mirror(mirror::Mirror::new(documents.join("Intend")));
            }
            let flag_store = FlagStore::new(&dir);
            let flags = flag_store.load();
            app.manage(AppState {
                store,
                flags: Arc::new(Mutex::new(flags)),
                flag_store: Arc::new(flag_store),
                last_day: Mutex::new(clock::today()),
                flush: FlushGate::new(),
                day_flush: FlushGate::new(),
                move_save: MoveSave::new(),
                checkin: checkin::CheckinRuntime::new(),
            });
            scheme::start_watch(app.handle().clone());
            desktop::build_windows(app.handle())?;
            desktop::attach_menu_handler(app.handle());
            let _tray = desktop::setup_tray(app.handle()).unwrap_or(false);
            desktop::handle_launch_mode(
                app.handle(),
                capture_on_start,
                preferences_on_start,
                background_on_start,
                startup_id_on_start.as_deref(),
            )?;
            desktop::start_day_watch(app.handle().clone());
            checkin::start(app.handle().clone());
            #[cfg(not(target_os = "linux"))]
            {
                let _ = shortcut::register_native(app.handle());
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_snapshot,
            commands::get_day,
            commands::save_draft,
            commands::discard_draft,
            commands::commit_thought,
            commands::set_intention,
            commands::save_reflection,
            commands::close_day,
            commands::reopen_day,
            commands::delete_thought,
            commands::delete_day,
            commands::skip_morning,
            commands::open_day,
            commands::open_capture,
            commands::hide_capture,
            commands::hide_companion,
            commands::show_companion,
            commands::hide_day,
            commands::quit_app,
            commands::flush_ack,
            commands::get_flags,
            commands::mark_hint_shown,
            commands::set_capture_size,
            commands::set_companion_size,
            commands::set_strip_size,
            commands::open_preferences,
            commands::hide_preferences,
            commands::get_desktop_status,
            commands::set_palette,
            commands::set_appearance,
            commands::set_masked,
            commands::set_keep_above,
            commands::set_launch_at_login,
            commands::setup_capture_shortcut,
            commands::popup_companion_menu,
            commands::check_in_shown,
            commands::record_check_in,
            commands::attach_check_in_note,
            commands::finish_check_in,
            commands::set_check_in,
            commands::set_check_in_every,
            commands::set_quiet_hours
        ])
        .build(tauri::generate_context!())
        .expect("error while building Intend")
        .run(|app, event| {
            if let RunEvent::ExitRequested { api, code, .. } = event {
                if code.is_none() {
                    api.prevent_exit();
                    let _ = app;
                }
            }
        });
}

#[cfg(test)]
mod acl_tests {
    use serde_json::Value;
    use std::fs;

    fn capability(name: &str) -> Value {
        let path = format!("capabilities/{name}.json");
        serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
    }

    fn permissions(name: &str) -> Vec<String> {
        capability(name)["permissions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|value| value.as_str().unwrap().to_string())
            .collect()
    }

    #[test]
    fn capabilities_are_minimal_and_commands_are_scoped() {
        for name in ["day", "companion", "capture", "preferences"] {
            let perms = permissions(name);
            assert!(
                !perms.iter().any(|perm| perm == "core:default"),
                "{name} still grants core:default"
            );
            assert!(perms.iter().any(|perm| perm == "core:event:default"));
            assert!(perms.iter().any(|perm| perm == "allow-flush-ack"));
        }

        let companion = permissions("companion");
        assert!(companion
            .iter()
            .any(|perm| perm == "core:window:allow-start-dragging"));
        assert!(companion
            .iter()
            .any(|perm| perm == "core:window:allow-cursor-position"));
        assert!(companion
            .iter()
            .any(|perm| perm == "core:window:allow-outer-position"));
        assert!(companion
            .iter()
            .any(|perm| perm == "core:window:allow-outer-size"));
        assert!(!companion.iter().any(|perm| perm == "allow-commit-thought"));
        assert!(!companion.iter().any(|perm| perm == "allow-delete-day"));
        assert!(companion.iter().any(|perm| perm == "allow-check-in-shown"));
        assert!(companion.iter().any(|perm| perm == "allow-record-check-in"));
        assert!(companion
            .iter()
            .any(|perm| perm == "allow-attach-check-in-note"));
        assert!(companion.iter().any(|perm| perm == "allow-finish-check-in"));
        assert!(!companion.iter().any(|perm| perm == "allow-set-check-in"));

        let capture = permissions("capture");
        assert!(capture.iter().any(|perm| perm == "allow-commit-thought"));
        assert!(!capture.iter().any(|perm| perm == "allow-delete-day"));
        assert!(!capture.iter().any(|perm| perm == "allow-set-intention"));
        assert!(!capture.iter().any(|perm| perm == "allow-check-in-shown"));
        assert!(!capture.iter().any(|perm| perm == "allow-record-check-in"));
        assert!(!capture
            .iter()
            .any(|perm| perm == "allow-attach-check-in-note"));
        assert!(!capture
            .iter()
            .any(|perm| perm == "core:window:allow-cursor-position"));

        let day = permissions("day");
        assert!(day.iter().any(|perm| perm == "allow-delete-day"));
        assert!(day.iter().any(|perm| perm == "allow-set-intention"));
        assert!(day.iter().any(|perm| perm == "allow-commit-thought"));
        assert!(day
            .iter()
            .any(|perm| perm == "core:window:allow-start-dragging"));
        assert!(day
            .iter()
            .any(|perm| perm == "core:window:allow-start-resize-dragging"));
        assert!(day.iter().any(|perm| perm == "allow-open-preferences"));
        assert!(!day.iter().any(|perm| perm == "allow-set-palette"));
        assert!(!day.iter().any(|perm| perm == "allow-set-appearance"));
        assert!(!day.iter().any(|perm| perm == "allow-check-in-shown"));
        assert!(!day.iter().any(|perm| perm == "allow-record-check-in"));
        assert!(!day.iter().any(|perm| perm == "allow-attach-check-in-note"));
        assert!(!day.iter().any(|perm| perm == "allow-finish-check-in"));
        assert!(!day
            .iter()
            .any(|perm| perm == "core:window:allow-cursor-position"));

        let prefs = permissions("preferences");
        assert!(prefs.iter().any(|perm| perm == "allow-set-palette"));
        assert!(prefs.iter().any(|perm| perm == "allow-set-appearance"));
        assert!(prefs.iter().any(|perm| perm == "allow-set-masked"));
        assert!(prefs.iter().any(|perm| perm == "allow-set-strip-size"));
        assert!(prefs.iter().any(|perm| perm == "allow-set-check-in"));
        assert!(prefs.iter().any(|perm| perm == "allow-set-check-in-every"));
        assert!(prefs.iter().any(|perm| perm == "allow-set-quiet-hours"));
        assert!(!prefs.iter().any(|perm| perm == "allow-check-in-shown"));
        assert!(!prefs.iter().any(|perm| perm == "allow-record-check-in"));
        assert!(!prefs
            .iter()
            .any(|perm| perm == "allow-attach-check-in-note"));
        assert!(!prefs.iter().any(|perm| perm == "allow-finish-check-in"));
        assert!(prefs.iter().any(|perm| perm == "allow-hide-companion"));
        assert!(prefs.iter().any(|perm| perm == "allow-show-companion"));
        assert!(prefs
            .iter()
            .any(|perm| perm == "allow-setup-capture-shortcut"));
        assert!(!prefs.iter().any(|perm| perm == "allow-commit-thought"));
        assert!(!prefs.iter().any(|perm| perm == "allow-delete-day"));
        assert!(!prefs
            .iter()
            .any(|perm| perm == "core:window:allow-cursor-position"));
        assert!(prefs
            .iter()
            .any(|perm| perm == "core:window:allow-start-dragging"));
        assert!(prefs
            .iter()
            .any(|perm| perm == "core:window:allow-start-resize-dragging"));
    }
}
