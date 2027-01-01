use std::sync::Mutex;
use tauri::AppHandle;

pub const SCHEME_LIGHT: &str = "light";
pub const SCHEME_DARK: &str = "dark";

static CACHE: Mutex<String> = Mutex::new(String::new());

pub fn cached_scheme() -> String {
    CACHE.lock().unwrap_or_else(|err| err.into_inner()).clone()
}

/// Start the Linux scheme watcher once for the process lifetime.
pub fn start_watch(app: AppHandle) {
    #[cfg(target_os = "linux")]
    watch::start(app);
    #[cfg(not(target_os = "linux"))]
    {
        let _ = app;
    }
}

fn store_scheme(next: String) {
    *CACHE.lock().unwrap_or_else(|err| err.into_inner()) = next;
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
    } else if lower.contains("prefer-light") {
        Some(SCHEME_LIGHT.to_string())
    } else if lower.contains("default") {
        Some(String::new())
    } else {
        None
    }
}

pub fn scheme_from_gdbus_line(line: &str) -> Option<String> {
    if !(line.contains("SettingChanged")
        && line.contains("org.freedesktop.appearance")
        && line.contains("color-scheme"))
    {
        return None;
    }
    match parse_portal_color_scheme(line) {
        Some(1) => Some(SCHEME_DARK.to_string()),
        Some(2) => Some(SCHEME_LIGHT.to_string()),
        Some(_) => Some(String::new()),
        None => None,
    }
}

pub fn scheme_from_gsettings_line(line: &str) -> Option<String> {
    let line = line.trim_start();
    if !line.starts_with("color-scheme:") {
        return None;
    }
    parse_gsettings_scheme(line)
}

fn scheme_from_portal_value(value: u32) -> String {
    match value {
        1 => SCHEME_DARK.to_string(),
        2 => SCHEME_LIGHT.to_string(),
        _ => String::new(),
    }
}

#[cfg(target_os = "linux")]
mod watch {
    use super::{
        cached_scheme, parse_gsettings_scheme, parse_portal_color_scheme, scheme_from_gdbus_line,
        scheme_from_gsettings_line, scheme_from_portal_value, store_scheme,
    };
    use std::io::{BufRead, BufReader, Read};
    use std::os::unix::process::CommandExt;
    use std::process::{Child, Command, Output, Stdio};
    use std::sync::Once;
    use std::time::{Duration, Instant};
    use tauri::{AppHandle, Emitter};

    const READ_TIMEOUT: Duration = Duration::from_millis(1500);
    const QUICK_EXIT: Duration = Duration::from_secs(1);
    const STABLE_LIFE: Duration = Duration::from_secs(30);
    const BACKOFF_START: Duration = Duration::from_secs(1);
    const BACKOFF_CAP: Duration = Duration::from_secs(60);

    static START: Once = Once::new();

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Backend {
        Gdbus,
        Gsettings,
    }

    pub fn start(app: AppHandle) {
        START.call_once(|| {
            std::thread::spawn(move || watch_loop(app));
        });
    }

    fn watch_loop(app: AppHandle) {
        let mut backend = Backend::Gdbus;
        let mut gdbus_quick_exits = 0u8;
        let mut backoff = BACKOFF_START;
        loop {
            let mut child = match spawn_monitor(backend) {
                Some(child) => child,
                None => {
                    if backend == Backend::Gdbus {
                        backend = Backend::Gsettings;
                        gdbus_quick_exits = 0;
                        continue;
                    }
                    std::thread::sleep(backoff);
                    backoff = next_backoff(backoff);
                    continue;
                }
            };
            let spawned_at = Instant::now();
            let (scheme, portal_ok) = read_scheme();
            if backend == Backend::Gdbus && !portal_ok {
                let _ = child.kill();
                let _ = child.wait();
                backend = Backend::Gsettings;
                gdbus_quick_exits = 0;
                continue;
            }
            if let Some(scheme) = scheme {
                apply_scheme_change(&app, scheme);
            }
            let died_during_prime = matches!(child.try_wait(), Ok(Some(_)));
            read_monitor_lines(&app, &mut child, backend);
            // The reader can stop on a non-UTF-8 line while the child lives on; end it so wait() returns.
            let _ = child.kill();
            let _ = child.wait();
            let lived = spawned_at.elapsed();
            if backend == Backend::Gdbus && (died_during_prime || lived < QUICK_EXIT) {
                gdbus_quick_exits = gdbus_quick_exits.saturating_add(1);
                if gdbus_quick_exits >= 2 {
                    backend = Backend::Gsettings;
                    gdbus_quick_exits = 0;
                }
            } else if backend == Backend::Gdbus {
                gdbus_quick_exits = 0;
            }
            if lived >= STABLE_LIFE {
                backoff = BACKOFF_START;
            }
            std::thread::sleep(backoff);
            if lived < STABLE_LIFE {
                backoff = next_backoff(backoff);
            }
        }
    }

    fn next_backoff(current: Duration) -> Duration {
        current.saturating_mul(2).min(BACKOFF_CAP)
    }

    fn spawn_monitor(backend: Backend) -> Option<Child> {
        match backend {
            Backend::Gdbus => spawn_child(
                "gdbus",
                &[
                    "monitor",
                    "--session",
                    "--dest",
                    "org.freedesktop.portal.Desktop",
                    "--object-path",
                    "/org/freedesktop/portal/desktop",
                ],
            ),
            Backend::Gsettings => spawn_child(
                "gsettings",
                &["monitor", "org.gnome.desktop.interface", "color-scheme"],
            ),
        }
    }

    fn spawn_child(program: &str, args: &[&str]) -> Option<Child> {
        let mut cmd = Command::new(program);
        cmd.args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        arm_pdeathsig(&mut cmd);
        cmd.spawn().ok()
    }

    fn arm_pdeathsig(cmd: &mut Command) {
        unsafe {
            cmd.pre_exec(|| {
                if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL) != 0 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }
    }

    fn read_monitor_lines(app: &AppHandle, child: &mut Child, backend: Backend) {
        let Some(stdout) = child.stdout.take() else {
            return;
        };
        let reader = BufReader::new(stdout);
        for line in reader.lines().map_while(Result::ok) {
            let next = match backend {
                Backend::Gdbus => scheme_from_gdbus_line(&line),
                Backend::Gsettings => scheme_from_gsettings_line(&line),
            };
            if let Some(next) = next {
                apply_scheme_change(app, next);
            }
        }
    }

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

    // None means the read failed: keep the cached scheme rather than overwrite it with unknown.
    fn read_scheme() -> (Option<String>, bool) {
        if let Some(value) = portal_color_scheme() {
            (Some(scheme_from_portal_value(value)), true)
        } else {
            (gsettings_scheme(), false)
        }
    }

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

    fn portal_read(method: &str) -> Option<u32> {
        let output = command_output(
            "gdbus",
            &[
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
            ],
        )?;
        if !output.status.success() {
            return None;
        }
        parse_portal_color_scheme(&String::from_utf8_lossy(&output.stdout))
    }

    fn gsettings_scheme() -> Option<String> {
        let output = command_output(
            "gsettings",
            &["get", "org.gnome.desktop.interface", "color-scheme"],
        )?;
        if !output.status.success() {
            return None;
        }
        parse_gsettings_scheme(&String::from_utf8_lossy(&output.stdout))
    }

    fn command_output(program: &str, args: &[&str]) -> Option<Output> {
        let mut child = Command::new(program)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let started = Instant::now();
        loop {
            match child.try_wait() {
                Ok(Some(status)) => {
                    let mut stdout = Vec::new();
                    if let Some(mut out) = child.stdout.take() {
                        let _ = out.read_to_end(&mut stdout);
                    }
                    return Some(Output {
                        status,
                        stdout,
                        stderr: Vec::new(),
                    });
                }
                Ok(None) => {
                    if started.elapsed() >= READ_TIMEOUT {
                        let _ = child.kill();
                        let _ = child.wait();
                        return None;
                    }
                    std::thread::sleep(Duration::from_millis(20));
                }
                Err(_) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return None;
                }
            }
        }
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
        assert_eq!(scheme_from_portal_value(0), "");
        assert_eq!(scheme_from_portal_value(1), SCHEME_DARK);
        assert_eq!(scheme_from_portal_value(2), SCHEME_LIGHT);
    }

    #[test]
    fn gsettings_default_is_unknown() {
        assert_eq!(
            parse_gsettings_scheme("'prefer-dark'\n").as_deref(),
            Some(SCHEME_DARK)
        );
        assert_eq!(parse_gsettings_scheme("'default'\n").as_deref(), Some(""));
        assert_eq!(
            parse_gsettings_scheme("'prefer-light'\n").as_deref(),
            Some(SCHEME_LIGHT)
        );
        assert_eq!(parse_gsettings_scheme("nope"), None);
    }

    #[test]
    fn gdbus_lines_need_setting_changed_appearance_and_color_scheme() {
        assert_eq!(
            scheme_from_gdbus_line(
                "/org/freedesktop/portal/desktop: org.freedesktop.portal.Settings.SettingChanged ('org.freedesktop.appearance', 'color-scheme', <uint32 1>)"
            )
            .as_deref(),
            Some(SCHEME_DARK)
        );
        assert_eq!(
            scheme_from_gdbus_line(
                "/org/freedesktop/portal/desktop: org.freedesktop.portal.Settings.SettingChanged ('org.freedesktop.appearance', 'color-scheme', <uint32 2>)"
            )
            .as_deref(),
            Some(SCHEME_LIGHT)
        );
        assert_eq!(
            scheme_from_gdbus_line(
                "/org/freedesktop/portal/desktop: org.freedesktop.portal.Settings.SettingChanged ('org.freedesktop.appearance', 'color-scheme', <uint32 0>)"
            )
            .as_deref(),
            Some("")
        );
        assert_eq!(
            scheme_from_gdbus_line("org.freedesktop.appearance color-scheme <uint32 1>"),
            None
        );
        assert_eq!(scheme_from_gdbus_line("unrelated signal"), None);
    }

    #[test]
    fn gsettings_monitor_lines_must_start_with_color_scheme() {
        assert_eq!(
            scheme_from_gsettings_line("color-scheme: 'prefer-dark'").as_deref(),
            Some(SCHEME_DARK)
        );
        assert_eq!(
            scheme_from_gsettings_line("color-scheme: 'default'").as_deref(),
            Some("")
        );
        assert_eq!(scheme_from_gsettings_line("'prefer-dark'"), None);
        assert_eq!(scheme_from_gsettings_line("gtk-theme: 'Adwaita'"), None);
    }
}
