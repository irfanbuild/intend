//! Capture shortcut: GNOME custom keybinding on Linux, native global shortcut elsewhere.

use crate::error::{IntendError, Result};
use std::collections::BTreeSet;
#[cfg(not(target_os = "linux"))]
use std::sync::Mutex;

#[cfg(not(target_os = "linux"))]
static NATIVE_BOUND: Mutex<Option<String>> = Mutex::new(None);

pub const MEDIA_KEYS: &str = "org.gnome.settings-daemon.plugins.media-keys";
pub const CUSTOM_SCHEMA: &str = "org.gnome.settings-daemon.plugins.media-keys.custom-keybinding";
pub const CUSTOM_PREFIX: &str =
    "/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/custom";
pub const DEFAULT_BINDING: &str = "<Primary><Shift>space";
pub const DEFAULT_DISPLAY: &str = "Ctrl+Shift+Space";
pub const SHORTCUT_NAME: &str = "Intend Capture";
pub const BINDING_TAKEN: &str = "Ctrl+Shift+Space is already used by another shortcut.";

#[derive(Debug, Clone)]
pub struct CustomBinding {
    pub path: String,
    pub command: String,
    pub binding: String,
}

pub fn shortcut_setup() -> &'static str {
    if cfg!(target_os = "linux") {
        "gnome"
    } else {
        "native"
    }
}

#[cfg(not(target_os = "linux"))]
pub fn native_shortcut_display() -> &'static str {
    #[cfg(target_os = "macos")]
    {
        "Cmd+Shift+Space"
    }
    #[cfg(not(target_os = "macos"))]
    {
        "Ctrl+Shift+Space"
    }
}

pub fn capture_shortcut_bound() -> Option<String> {
    #[cfg(target_os = "linux")]
    {
        capture_shortcut_bound_in(&load_custom_bindings().ok()?)
    }
    #[cfg(not(target_os = "linux"))]
    {
        NATIVE_BOUND.lock().ok().and_then(|bound| bound.clone())
    }
}

#[cfg(not(target_os = "linux"))]
pub fn register_native(app: &tauri::AppHandle) -> Result<()> {
    use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Shortcut};

    let shortcut = Shortcut::new(Some(native_modifiers()), Code::Space);
    app.global_shortcut()
        .register(shortcut)
        .map_err(|err| IntendError::Message(err.to_string()))?;
    if let Ok(mut bound) = NATIVE_BOUND.lock() {
        *bound = Some(native_shortcut_display().to_string());
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn native_modifiers() -> tauri_plugin_global_shortcut::Modifiers {
    tauri_plugin_global_shortcut::Modifiers::SUPER | tauri_plugin_global_shortcut::Modifiers::SHIFT
}

#[cfg(target_os = "windows")]
fn native_modifiers() -> tauri_plugin_global_shortcut::Modifiers {
    tauri_plugin_global_shortcut::Modifiers::CONTROL
        | tauri_plugin_global_shortcut::Modifiers::SHIFT
}

pub fn capture_shortcut_bound_in(entries: &[CustomBinding]) -> Option<String> {
    for entry in entries {
        if command_runs_capture(&entry.command) {
            let display = display_binding(&entry.binding);
            if !display.is_empty() {
                return Some(display);
            }
        }
    }
    None
}

pub fn setup_capture_shortcut() -> Result<String> {
    #[cfg(not(target_os = "linux"))]
    {
        capture_shortcut_bound()
            .ok_or_else(|| IntendError::Message("Could not register the capture shortcut.".into()))
    }
    #[cfg(target_os = "linux")]
    {
        setup_gnome_capture_shortcut()
    }
}

#[cfg(target_os = "linux")]
fn setup_gnome_capture_shortcut() -> Result<String> {
    let entries = load_custom_bindings()?;
    if let Some(bound) = capture_shortcut_bound_in(&entries) {
        return Ok(bound);
    }
    let reuse = unbound_capture_path(&entries);
    if default_binding_taken(&entries, reuse.as_deref()) {
        return Err(IntendError::Message(BINDING_TAKEN.into()));
    }
    if let Some(path) = reuse {
        write_capture_entry(&path)?;
        return Ok(DEFAULT_DISPLAY.to_string());
    }
    let mut paths: Vec<String> = entries.iter().map(|entry| entry.path.clone()).collect();
    let path = next_custom_path(&paths);
    write_capture_entry(&path)?;
    paths.push(path);
    set_media_keys("custom-keybindings", &format_path_list(&paths))?;
    Ok(DEFAULT_DISPLAY.to_string())
}

pub fn command_runs_capture(command: &str) -> bool {
    let text = unquote(command.trim());
    let lower = text.to_ascii_lowercase();
    lower.contains("--capture") && lower.contains("intend")
}

pub fn display_binding(binding: &str) -> String {
    let raw = unquote(binding.trim());
    if raw.is_empty() || raw.eq_ignore_ascii_case("disabled") {
        return String::new();
    }
    let mut rest = raw.as_str();
    let mut parts: Vec<String> = Vec::new();
    while rest.starts_with('<') {
        let Some(end) = rest.find('>') else {
            break;
        };
        let token = &rest[1..end];
        parts.push(display_modifier(token));
        rest = &rest[end + 1..];
    }
    if !rest.is_empty() {
        parts.push(display_key(rest));
    }
    parts.join("+")
}

pub fn normalize_binding(binding: &str) -> String {
    let raw = unquote(binding.trim());
    if raw.is_empty() || raw.eq_ignore_ascii_case("disabled") {
        return String::new();
    }
    let mut rest = raw.as_str();
    let mut modifiers = BTreeSet::new();
    while rest.starts_with('<') {
        let Some(end) = rest.find('>') else {
            break;
        };
        modifiers.insert(canonical_modifier(&rest[1..end]));
        rest = &rest[end + 1..];
    }
    let key = rest.to_ascii_lowercase();
    let mut parts: Vec<String> = modifiers.into_iter().collect();
    if !key.is_empty() {
        parts.push(key);
    }
    parts.join("+")
}

pub fn bindings_match(left: &str, right: &str) -> bool {
    let a = normalize_binding(left);
    let b = normalize_binding(right);
    !a.is_empty() && a == b
}

pub fn default_binding_taken(entries: &[CustomBinding], skip_path: Option<&str>) -> bool {
    entries.iter().any(|entry| {
        skip_path != Some(entry.path.as_str()) && bindings_match(&entry.binding, DEFAULT_BINDING)
    })
}

pub fn unbound_capture_path(entries: &[CustomBinding]) -> Option<String> {
    entries.iter().find_map(|entry| {
        if command_runs_capture(&entry.command) && display_binding(&entry.binding).is_empty() {
            Some(entry.path.clone())
        } else {
            None
        }
    })
}

pub fn parse_path_list(raw: &str) -> Vec<String> {
    let text = raw.trim();
    if text.is_empty() || text == "@as []" || text == "[]" {
        return Vec::new();
    }
    let inner = text
        .strip_prefix("@as ")
        .unwrap_or(text)
        .trim()
        .trim_start_matches('[')
        .trim_end_matches(']');
    inner
        .split(',')
        .map(|part| unquote(part.trim()))
        .filter(|part| !part.is_empty())
        .collect()
}

pub fn next_custom_path(existing: &[String]) -> String {
    for index in 0.. {
        let path = format!("{CUSTOM_PREFIX}{index}/");
        if !existing.iter().any(|item| item == &path) {
            return path;
        }
    }
    unreachable!()
}

pub fn format_path_list(paths: &[String]) -> String {
    let inner = paths
        .iter()
        .map(|path| format!("'{path}'"))
        .collect::<Vec<_>>()
        .join(", ");
    format!("[{inner}]")
}

#[cfg(target_os = "linux")]
fn write_capture_entry(path: &str) -> Result<()> {
    set_custom(path, "name", SHORTCUT_NAME)?;
    set_custom(path, "command", &capture_command())?;
    set_custom(path, "binding", DEFAULT_BINDING)?;
    Ok(())
}

#[cfg(target_os = "linux")]
fn load_custom_bindings() -> Result<Vec<CustomBinding>> {
    let paths = list_custom_paths()?;
    let mut entries = Vec::new();
    for path in paths {
        entries.push(CustomBinding {
            command: get_custom(&path, "command").unwrap_or_default(),
            binding: get_custom(&path, "binding").unwrap_or_default(),
            path,
        });
    }
    Ok(entries)
}

#[cfg(target_os = "linux")]
fn capture_command() -> String {
    match std::env::current_exe() {
        Ok(path) => format!("{} --capture", shell_quote(&path.to_string_lossy())),
        Err(_) => "intend --capture".into(),
    }
}

#[cfg(target_os = "linux")]
fn shell_quote(path: &str) -> String {
    if path
        .chars()
        .any(|ch| ch.is_whitespace() || matches!(ch, '"' | '\'' | '\\'))
    {
        format!("\"{}\"", path.replace('\\', "\\\\").replace('"', "\\\""))
    } else {
        path.to_string()
    }
}

fn canonical_modifier(token: &str) -> String {
    match token.to_ascii_lowercase().as_str() {
        "primary" | "control" | "ctrl" => "control".into(),
        "shift" => "shift".into(),
        "alt" | "mod1" => "alt".into(),
        "super" | "mod4" => "super".into(),
        other => other.to_string(),
    }
}

fn display_modifier(token: &str) -> String {
    match token.to_ascii_lowercase().as_str() {
        "primary" | "control" | "ctrl" => "Ctrl".into(),
        "shift" => "Shift".into(),
        "alt" | "mod1" => "Alt".into(),
        "super" | "mod4" => "Super".into(),
        other => {
            let mut chars = other.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                None => String::new(),
            }
        }
    }
}

fn display_key(key: &str) -> String {
    if key.eq_ignore_ascii_case("space") {
        "Space".into()
    } else if key.len() == 1 {
        key.to_ascii_uppercase()
    } else {
        let mut chars = key.chars();
        match chars.next() {
            Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
            None => String::new(),
        }
    }
}

fn unquote(value: &str) -> String {
    let text = value.trim();
    if (text.starts_with('\'') && text.ends_with('\''))
        || (text.starts_with('"') && text.ends_with('"'))
    {
        text[1..text.len() - 1].to_string()
    } else {
        text.to_string()
    }
}

#[cfg(target_os = "linux")]
fn list_custom_paths() -> Result<Vec<String>> {
    Ok(parse_path_list(&gsettings(&[
        "get",
        MEDIA_KEYS,
        "custom-keybindings",
    ])?))
}

#[cfg(target_os = "linux")]
fn get_custom(path: &str, key: &str) -> Result<String> {
    gsettings(&["get", &format!("{CUSTOM_SCHEMA}:{path}"), key])
}

#[cfg(target_os = "linux")]
fn set_custom(path: &str, key: &str, value: &str) -> Result<()> {
    gsettings_set(&["set", &format!("{CUSTOM_SCHEMA}:{path}"), key, value])
}

#[cfg(target_os = "linux")]
fn set_media_keys(key: &str, value: &str) -> Result<()> {
    gsettings_set(&["set", MEDIA_KEYS, key, value])
}

#[cfg(target_os = "linux")]
fn gsettings(args: &[&str]) -> Result<String> {
    let output = std::process::Command::new("gsettings")
        .args(args)
        .output()
        .map_err(|err| IntendError::Message(err.to_string()))?;
    if !output.status.success() {
        return Err(IntendError::Message(
            "Could not read the desktop shortcut.".into(),
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

#[cfg(target_os = "linux")]
fn gsettings_set(args: &[&str]) -> Result<()> {
    let output = std::process::Command::new("gsettings")
        .args(args)
        .output()
        .map_err(|err| IntendError::Message(err.to_string()))?;
    if !output.status.success() {
        return Err(IntendError::Message(
            "Could not set the desktop shortcut.".into(),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(path: &str, command: &str, binding: &str) -> CustomBinding {
        CustomBinding {
            path: path.into(),
            command: command.into(),
            binding: binding.into(),
        }
    }

    #[test]
    fn detects_intend_capture_commands() {
        assert!(command_runs_capture("intend --capture"));
        assert!(command_runs_capture("'/usr/bin/intend' --capture"));
        assert!(command_runs_capture("\"/opt/Intend App/intend\" --capture"));
        assert!(!command_runs_capture("intend"));
        assert!(!command_runs_capture("other --capture"));
    }

    #[test]
    fn empty_binding_is_not_bound() {
        let entries = [entry(
            "/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/custom0/",
            "intend --capture",
            "",
        )];
        assert!(capture_shortcut_bound_in(&entries).is_none());
        assert_eq!(
            unbound_capture_path(&entries).as_deref(),
            Some("/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/custom0/")
        );
    }

    #[test]
    fn parses_gsettings_path_lists() {
        assert!(parse_path_list("@as []").is_empty());
        assert_eq!(
            parse_path_list(
                "['/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/custom0/']"
            ),
            vec!["/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/custom0/"]
        );
        assert_eq!(
            next_custom_path(&[
                "/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/custom0/".into()
            ]),
            "/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/custom1/"
        );
    }

    #[test]
    fn formats_gnome_bindings_for_preferences() {
        assert_eq!(
            display_binding("'<Primary><Shift>space'"),
            "Ctrl+Shift+Space"
        );
        assert_eq!(display_binding("<Control><Shift>space"), "Ctrl+Shift+Space");
        assert_eq!(display_binding(""), "");
    }

    #[test]
    fn primary_and_control_bindings_match() {
        assert!(bindings_match(
            "<Primary><Shift>space",
            "<Control><Shift>Space"
        ));
        assert!(bindings_match(
            "<Shift><Primary>space",
            "<primary><shift>SPACE"
        ));
        assert!(!bindings_match("<Primary><Shift>space", "<Primary>space"));
    }

    #[test]
    fn native_shortcut_label_matches_the_platform() {
        #[cfg(target_os = "macos")]
        assert_eq!(native_shortcut_display(), "Cmd+Shift+Space");
        #[cfg(target_os = "windows")]
        assert_eq!(native_shortcut_display(), "Ctrl+Shift+Space");
        assert_eq!(
            shortcut_setup(),
            if cfg!(target_os = "linux") {
                "gnome"
            } else {
                "native"
            }
        );
    }

    #[test]
    fn default_binding_conflict_ignores_the_reused_intend_entry() {
        let other = entry(
            "/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/custom0/",
            "gnome-terminal",
            "<Control><Shift>space",
        );
        assert!(default_binding_taken(std::slice::from_ref(&other), None));
        let intend = entry(
            "/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/custom1/",
            "intend --capture",
            "",
        );
        assert!(!default_binding_taken(
            std::slice::from_ref(&intend),
            Some(intend.path.as_str())
        ));
        assert!(default_binding_taken(&[other, intend], None));
    }
}
