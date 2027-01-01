use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};

pub const SCHEME_LIGHT: &str = "light";
pub const SCHEME_DARK: &str = "dark";

static LAST: Mutex<String> = Mutex::new(String::new());

/// Resolved OS scheme for the webview. Empty on non-Linux so the page uses matchMedia.
pub fn ui_scheme() -> String {
    current()
}

pub fn prefers_dark() -> bool {
    current() == SCHEME_DARK
}

pub fn current() -> String {
    #[cfg(target_os = "linux")]
    {
        linux_scheme()
    }
    #[cfg(not(target_os = "linux"))]
    {
        String::new()
    }
}

pub fn start_watch(app: AppHandle) {
    let initial = current();
    if let Ok(mut last) = LAST.lock() {
        *last = initial.clone();
    }
    if let Ok(mut flags) = app.state::<crate::AppState>().flags.lock() {
        flags.system_scheme = initial;
    }
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_secs(5));
        let next = current();
        let changed = {
            let mut last = LAST.lock().unwrap_or_else(|err| err.into_inner());
            if *last == next {
                false
            } else {
                *last = next.clone();
                true
            }
        };
        if !changed {
            continue;
        }
        if let Ok(mut flags) = app.state::<crate::AppState>().flags.lock() {
            flags.system_scheme = next;
        }
        let _ = app.emit("intend://changed", ());
        crate::desktop::apply_opaque_paper(&app);
    });
}

#[cfg(target_os = "linux")]
fn linux_scheme() -> String {
    if let Some(dark) = portal_prefers_dark() {
        return if dark {
            SCHEME_DARK.to_string()
        } else {
            SCHEME_LIGHT.to_string()
        };
    }
    if gsettings_prefers_dark() {
        SCHEME_DARK.to_string()
    } else {
        SCHEME_LIGHT.to_string()
    }
}

#[cfg(target_os = "linux")]
fn portal_prefers_dark() -> Option<bool> {
    for method in [
        "org.freedesktop.portal.Settings.ReadOne",
        "org.freedesktop.portal.Settings.Read",
    ] {
        if let Some(value) = portal_color_scheme(method) {
            return match value {
                1 => Some(true),
                2 => Some(false),
                _ => None,
            };
        }
    }
    None
}

#[cfg(target_os = "linux")]
fn portal_color_scheme(method: &str) -> Option<u32> {
    let output = std::process::Command::new("gdbus")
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
fn gsettings_prefers_dark() -> bool {
    let output = std::process::Command::new("gsettings")
        .args(["get", "org.gnome.desktop.interface", "color-scheme"])
        .output();
    match output {
        Ok(output) if output.status.success() => {
            parse_gsettings_color_scheme(&String::from_utf8_lossy(&output.stdout))
        }
        _ => false,
    }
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

pub fn parse_gsettings_color_scheme(text: &str) -> bool {
    text.to_ascii_lowercase().contains("prefer-dark")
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
        assert!(parse_gsettings_color_scheme("'prefer-dark'\n"));
        assert!(!parse_gsettings_color_scheme("'default'\n"));
        assert!(!parse_gsettings_color_scheme("'prefer-light'\n"));
    }
}
