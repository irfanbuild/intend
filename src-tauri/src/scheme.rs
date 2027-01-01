use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};

pub const SCHEME_LIGHT: &str = "light";
pub const SCHEME_DARK: &str = "dark";

static CACHE: Mutex<String> = Mutex::new(String::new());
static WATCH_GEN: AtomicU64 = AtomicU64::new(0);
static WATCHING: AtomicBool = AtomicBool::new(false);
static STOPPING: AtomicBool = AtomicBool::new(false);
static CHILD: Mutex<Option<Child>> = Mutex::new(None);
#[cfg(target_os = "linux")]
static PORTAL_OK: AtomicBool = AtomicBool::new(false);

pub fn cached_scheme() -> String {
    CACHE.lock().unwrap_or_else(|err| err.into_inner()).clone()
}

/// One-time OS read. Call off the main thread before windows are built.
pub fn prime_cache() {
    store_scheme(read_scheme_once());
}

pub fn sync_watch(app: AppHandle) {
    #[cfg(target_os = "linux")]
    {
        let appearance = app
            .state::<crate::AppState>()
            .flags
            .lock()
            .expect("flags")
            .appearance
            .clone();
        if crate::flags::normalize_appearance(&appearance) == crate::flags::APPEARANCE_SYSTEM {
            start_linux_watch(app);
        } else {
            stop_watch();
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = app;
    }
}

pub fn stop_watch() {
    STOPPING.store(true, Ordering::SeqCst);
    WATCHING.store(false, Ordering::SeqCst);
    WATCH_GEN.fetch_add(1, Ordering::SeqCst);
    kill_child();
}

fn store_scheme(next: String) {
    *CACHE.lock().unwrap_or_else(|err| err.into_inner()) = next;
}

fn read_scheme_once() -> String {
    #[cfg(target_os = "linux")]
    {
        linux_scheme()
    }
    #[cfg(not(target_os = "linux"))]
    {
        String::new()
    }
}

fn kill_child() {
    if let Some(mut child) = CHILD.lock().unwrap_or_else(|err| err.into_inner()).take() {
        let _ = child.kill();
        let _ = child.wait();
    }
}

#[cfg(target_os = "linux")]
fn start_linux_watch(app: AppHandle) {
    if WATCHING.swap(true, Ordering::SeqCst) {
        return;
    }
    STOPPING.store(false, Ordering::SeqCst);
    let gen = WATCH_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    std::thread::spawn(move || linux_watch_loop(app, gen));
}

#[cfg(target_os = "linux")]
fn linux_watch_loop(app: AppHandle, gen: u64) {
    let mut respawns = 0;
    loop {
        if WATCH_GEN.load(Ordering::SeqCst) != gen || STOPPING.load(Ordering::SeqCst) {
            break;
        }
        let mut child = match spawn_monitor() {
            Some(child) => child,
            None => break,
        };
        let stdout = child.stdout.take();
        *CHILD.lock().unwrap_or_else(|err| err.into_inner()) = Some(child);
        if let Some(stdout) = stdout {
            let reader = BufReader::new(stdout);
            for line in reader.lines().map_while(Result::ok) {
                if WATCH_GEN.load(Ordering::SeqCst) != gen || STOPPING.load(Ordering::SeqCst) {
                    break;
                }
                if let Some(next) = scheme_from_monitor_line(&line) {
                    apply_scheme_change(&app, next);
                }
            }
        }
        kill_child();
        if WATCH_GEN.load(Ordering::SeqCst) != gen || STOPPING.load(Ordering::SeqCst) {
            break;
        }
        if respawns >= 1 {
            break;
        }
        respawns += 1;
        std::thread::sleep(Duration::from_secs(1));
    }
    if WATCH_GEN.load(Ordering::SeqCst) == gen {
        WATCHING.store(false, Ordering::SeqCst);
    }
}

#[cfg(target_os = "linux")]
fn spawn_monitor() -> Option<Child> {
    if PORTAL_OK.load(Ordering::SeqCst) {
        if let Some(child) = spawn_child(
            "gdbus",
            &[
                "monitor",
                "--session",
                "--dest",
                "org.freedesktop.portal.Desktop",
                "--object-path",
                "/org/freedesktop/portal/desktop",
            ],
        ) {
            return Some(child);
        }
    }
    spawn_child(
        "gsettings",
        &["monitor", "org.gnome.desktop.interface", "color-scheme"],
    )
}

#[cfg(target_os = "linux")]
fn spawn_child(program: &str, args: &[&str]) -> Option<Child> {
    Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()
}

#[cfg(target_os = "linux")]
fn apply_scheme_change(app: &AppHandle, next: String) {
    let previous = cached_scheme();
    if previous == next {
        return;
    }
    store_scheme(next.clone());
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        let _ = handle.emit("intend://changed", ());
        crate::desktop::apply_opaque_paper_for(&handle, &next);
    });
}

#[cfg(target_os = "linux")]
fn linux_scheme() -> String {
    if let Some(value) = portal_color_scheme() {
        PORTAL_OK.store(true, Ordering::SeqCst);
        match value {
            1 => return SCHEME_DARK.to_string(),
            2 => return SCHEME_LIGHT.to_string(),
            _ => {}
        }
    }
    gsettings_scheme().unwrap_or_default()
}

#[cfg(target_os = "linux")]
fn portal_color_scheme() -> Option<u32> {
    for method in [
        "org.freedesktop.portal.Settings.ReadOne",
        "org.freedesktop.portal.Settings.Read",
    ] {
        if let Some(value) = portal_read(method) {
            return Some(value);
        }
    }
    None
}

#[cfg(target_os = "linux")]
fn portal_read(method: &str) -> Option<u32> {
    let output = Command::new("gdbus")
        .args([
            "call",
            "--session",
            "--dest",
            "org.freedesktop.portal.Desktop",
            "--object-path",
            "/org/freedesktop/portal/desktop",
            "--method",
            method,
            "org.freedesktop.appearance",
            "color-scheme",
        ])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    parse_portal_color_scheme(&String::from_utf8_lossy(&output.stdout))
}

#[cfg(target_os = "linux")]
fn gsettings_scheme() -> Option<String> {
    let output = Command::new("gsettings")
        .args(["get", "org.gnome.desktop.interface", "color-scheme"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    parse_gsettings_scheme(&String::from_utf8_lossy(&output.stdout))
}

pub fn parse_portal_color_scheme(text: &str) -> Option<u32> {
    let marker = "uint32 ";
    let start = text.find(marker)? + marker.len();
    let digits: String = text[start..]
        .chars()
        .take_while(|ch| ch.is_ascii_digit())
        .collect();
    digits.parse().ok()
}

pub fn parse_gsettings_scheme(text: &str) -> Option<String> {
    let lower = text.to_ascii_lowercase();
    if lower.contains("prefer-dark") {
        Some(SCHEME_DARK.to_string())
    } else if lower.contains("prefer-light") || lower.contains("default") {
        Some(SCHEME_LIGHT.to_string())
    } else {
        None
    }
}

pub fn scheme_from_monitor_line(line: &str) -> Option<String> {
    if line.contains("org.freedesktop.appearance") && line.contains("color-scheme") {
        return match parse_portal_color_scheme(line) {
            Some(1) => Some(SCHEME_DARK.to_string()),
            Some(2) => Some(SCHEME_LIGHT.to_string()),
            Some(_) => Some(String::new()),
            None => None,
        };
    }
    if line.contains("color-scheme") || line.contains("prefer-") || line.contains("default") {
        parse_gsettings_scheme(line)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portal_read_and_read_one_yield_the_scheme_value() {
        assert_eq!(parse_portal_color_scheme("(<<uint32 1>>,)"), Some(1));
        assert_eq!(parse_portal_color_scheme("(<uint32 1>,)"), Some(1));
        assert_eq!(parse_portal_color_scheme("(<uint32 2>,)"), Some(2));
        assert_eq!(parse_portal_color_scheme("(<uint32 0>,)"), Some(0));
        assert_eq!(parse_portal_color_scheme("nope"), None);
    }

    #[test]
    fn gsettings_prefer_dark_is_dark() {
        assert_eq!(
            parse_gsettings_scheme("'prefer-dark'\n").as_deref(),
            Some(SCHEME_DARK)
        );
        assert_eq!(
            parse_gsettings_scheme("'default'\n").as_deref(),
            Some(SCHEME_LIGHT)
        );
        assert_eq!(
            parse_gsettings_scheme("'prefer-light'\n").as_deref(),
            Some(SCHEME_LIGHT)
        );
        assert_eq!(parse_gsettings_scheme("nope"), None);
    }

    #[test]
    fn monitor_lines_update_only_for_color_scheme() {
        assert_eq!(
            scheme_from_monitor_line(
                "/org/freedesktop/portal/desktop: org.freedesktop.portal.Settings.SettingChanged ('org.freedesktop.appearance', 'color-scheme', <uint32 1>)"
            )
            .as_deref(),
            Some(SCHEME_DARK)
        );
        assert_eq!(
            scheme_from_monitor_line("color-scheme: 'prefer-dark'").as_deref(),
            Some(SCHEME_DARK)
        );
        assert_eq!(scheme_from_monitor_line("unrelated signal"), None);
    }
}
