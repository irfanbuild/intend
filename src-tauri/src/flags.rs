use crate::error::Result;
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub const PALETTE_BLUE: &str = "blue";
pub const PALETTE_MIST: &str = "mist";
pub const PALETTE_ORIGINAL: &str = "original";
pub const APPEARANCE_SYSTEM: &str = "system";
pub const APPEARANCE_LIGHT: &str = "light";
pub const APPEARANCE_DARK: &str = "dark";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Flags {
    #[serde(default)]
    pub hint_shown: bool,
    #[serde(default)]
    pub companion_hidden: bool,
    #[serde(default)]
    pub skipped_day: Option<String>,
    #[serde(default = "default_palette")]
    pub palette: String,
    #[serde(default = "default_appearance")]
    pub appearance: String,
    /// Resolved OS scheme for System appearance. Not persisted.
    #[serde(default)]
    pub system_scheme: String,
    #[serde(default)]
    pub masked: bool,
    #[serde(default = "default_keep_above")]
    pub keep_above: bool,
    #[serde(default)]
    pub launch_at_login: bool,
    #[serde(default)]
    pub companion_x: Option<f64>,
    #[serde(default)]
    pub companion_y: Option<f64>,
    /// TODO: markdown mirror folder; default ~/Documents/Intend/
    #[serde(default)]
    pub mirror_folder: Option<String>,
    /// 0 = saved before Always on top defaulted on. Hidden on Wayland, so false was never a choice.
    #[serde(default)]
    pub settings_gen: u32,
    /// Missing on flags saved before Strip size: keep today's 60 px look.
    #[serde(default = "legacy_strip_height")]
    pub strip_height: f64,
    /// Missing on flags saved before Strip size: keep today's 560 px cap.
    #[serde(default = "legacy_strip_max_width")]
    pub strip_max_width: f64,
    #[serde(default = "default_check_in")]
    pub check_in: bool,
    #[serde(default = "default_check_in_every")]
    pub check_in_every: u32,
    #[serde(default = "default_quiet_start")]
    pub quiet_start: String,
    #[serde(default = "default_quiet_end")]
    pub quiet_end: String,
}

pub const STRIP_HEIGHT_MIN: f64 = 28.0;
pub const STRIP_HEIGHT_MAX: f64 = 80.0;
pub const STRIP_HEIGHT_REGULAR: f64 = 48.0;
pub const STRIP_HEIGHT_ROOMY: f64 = 60.0;
pub const STRIP_MAX_WIDTH_MIN: f64 = 240.0;
pub const STRIP_MAX_WIDTH_MAX: f64 = 900.0;
pub const STRIP_MAX_WIDTH_DEFAULT: f64 = 560.0;
pub const STRIP_HINT_EXTRA: f64 = 48.0;
pub const STRIP_DESIGN_HEIGHT: f64 = 60.0;
pub const STRIP_MASKED_WIDTH: f64 = 202.0;
pub const CHECK_IN_EVERY_DEFAULT: u32 = 90;
pub const CHECK_IN_EVERY_MIN: u32 = 1;
pub const CHECK_IN_EVERY_MAX: u32 = 480;
pub const QUIET_START_DEFAULT: &str = "19:00";
pub const QUIET_END_DEFAULT: &str = "09:00";
pub const CHECKIN_EXTRA: f64 = 70.0;

impl Default for Flags {
    fn default() -> Self {
        Self {
            hint_shown: false,
            companion_hidden: false,
            skipped_day: None,
            palette: default_palette(),
            appearance: default_appearance(),
            system_scheme: String::new(),
            masked: false,
            keep_above: true,
            launch_at_login: false,
            companion_x: None,
            companion_y: None,
            mirror_folder: None,
            settings_gen: 1,
            strip_height: STRIP_HEIGHT_REGULAR,
            strip_max_width: STRIP_MAX_WIDTH_DEFAULT,
            check_in: true,
            check_in_every: CHECK_IN_EVERY_DEFAULT,
            quiet_start: default_quiet_start(),
            quiet_end: default_quiet_end(),
        }
    }
}

fn default_palette() -> String {
    PALETTE_BLUE.to_string()
}

fn default_appearance() -> String {
    APPEARANCE_SYSTEM.to_string()
}

fn default_keep_above() -> bool {
    true
}

fn legacy_strip_height() -> f64 {
    STRIP_HEIGHT_ROOMY
}

fn legacy_strip_max_width() -> f64 {
    STRIP_MAX_WIDTH_DEFAULT
}

fn default_check_in() -> bool {
    true
}

fn default_check_in_every() -> u32 {
    CHECK_IN_EVERY_DEFAULT
}

fn default_quiet_start() -> String {
    QUIET_START_DEFAULT.to_string()
}

fn default_quiet_end() -> String {
    QUIET_END_DEFAULT.to_string()
}

pub fn normalize_check_in_every(value: u32) -> u32 {
    if value == 0 {
        CHECK_IN_EVERY_DEFAULT
    } else {
        value.clamp(CHECK_IN_EVERY_MIN, CHECK_IN_EVERY_MAX)
    }
}

pub fn normalize_hhmm(value: &str, fallback: &str) -> String {
    match parse_hhmm(value) {
        Some(minutes) => format!("{:02}:{:02}", minutes / 60, minutes % 60),
        None => fallback.to_string(),
    }
}

pub fn parse_hhmm(value: &str) -> Option<u32> {
    let head = value.get(..5)?;
    if !head.is_ascii() {
        return None;
    }
    let bytes = head.as_bytes();
    if bytes[2] != b':'
        || !bytes[0].is_ascii_digit()
        || !bytes[1].is_ascii_digit()
        || !bytes[3].is_ascii_digit()
        || !bytes[4].is_ascii_digit()
    {
        return None;
    }
    let hour = u32::from(bytes[0] - b'0') * 10 + u32::from(bytes[1] - b'0');
    let minute = u32::from(bytes[3] - b'0') * 10 + u32::from(bytes[4] - b'0');
    if hour > 23 || minute > 59 {
        return None;
    }
    Some(hour * 60 + minute)
}

pub fn clamp_strip_height(value: f64) -> f64 {
    if !value.is_finite() {
        return STRIP_HEIGHT_REGULAR;
    }
    value.round().clamp(STRIP_HEIGHT_MIN, STRIP_HEIGHT_MAX)
}

pub fn clamp_strip_max_width(value: f64) -> f64 {
    if !value.is_finite() {
        return STRIP_MAX_WIDTH_DEFAULT;
    }
    value
        .round()
        .clamp(STRIP_MAX_WIDTH_MIN, STRIP_MAX_WIDTH_MAX)
}

pub fn strip_scale(height: f64) -> f64 {
    clamp_strip_height(height) / STRIP_DESIGN_HEIGHT
}

pub fn strip_masked_width(height: f64) -> f64 {
    (STRIP_MASKED_WIDTH * strip_scale(height)).round().max(90.0)
}

pub fn normalize_palette(value: &str) -> String {
    match value {
        PALETTE_MIST | PALETTE_ORIGINAL | PALETTE_BLUE => value.to_string(),
        _ => default_palette(),
    }
}

pub fn normalize_appearance(value: &str) -> String {
    match value {
        APPEARANCE_LIGHT | APPEARANCE_DARK | APPEARANCE_SYSTEM => value.to_string(),
        _ => default_appearance(),
    }
}

impl Flags {
    pub fn sanitized(mut self) -> Self {
        self.palette = normalize_palette(&self.palette);
        self.appearance = normalize_appearance(&self.appearance);
        if self.settings_gen < 1 {
            self.keep_above = true;
            self.settings_gen = 1;
        }
        self.strip_height = clamp_strip_height(self.strip_height);
        self.strip_max_width = clamp_strip_max_width(self.strip_max_width);
        self.check_in_every = normalize_check_in_every(self.check_in_every);
        self.quiet_start = normalize_hhmm(&self.quiet_start, QUIET_START_DEFAULT);
        self.quiet_end = normalize_hhmm(&self.quiet_end, QUIET_END_DEFAULT);
        self
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DesktopStatus {
    pub wayland: bool,
    pub keep_above_supported: bool,
    pub shortcut_bound: Option<String>,
    pub capture_command: String,
    /// "gnome" on Linux, "native" on macOS and Windows.
    pub shortcut_setup: String,
    /// Where the daily notes and the database live, shown in Preferences.
    pub notes_folder: Option<String>,
    pub data_folder: Option<String>,
}

pub struct FlagStore {
    path: PathBuf,
    save_lock: Mutex<()>,
}

impl FlagStore {
    pub fn new(dir: &Path) -> Self {
        Self {
            path: dir.join("flags.json"),
            save_lock: Mutex::new(()),
        }
    }

    pub fn load(&self) -> Flags {
        fs::read_to_string(&self.path)
            .ok()
            .and_then(|text| serde_json::from_str::<Flags>(&text).ok())
            .unwrap_or_default()
            .sanitized()
    }

    pub fn save(&self, flags: &Flags) -> Result<()> {
        let _guard = self.save_lock.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)?;
            crate::privacy::restrict_dir(parent)?;
        }
        let tmp = self.path.with_extension("json.tmp");
        {
            let mut file = File::create(&tmp)?;
            let mut value = serde_json::to_value(flags)?;
            if let Some(object) = value.as_object_mut() {
                object.remove("systemScheme");
            }
            file.write_all(&serde_json::to_vec_pretty(&value)?)?;
            file.sync_all()?;
        }
        crate::privacy::restrict_file(&tmp)?;
        crate::privacy::replace_file(&tmp, &self.path)?;
        crate::privacy::restrict_file(&self.path)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_palette_is_pale_blue_and_unknown_values_fall_back() {
        let flags = Flags::default();
        assert_eq!(flags.palette, PALETTE_BLUE);
        assert_eq!(normalize_palette("mist"), PALETTE_MIST);
        assert_eq!(normalize_palette("nope"), PALETTE_BLUE);
        assert_eq!(flags.appearance, APPEARANCE_SYSTEM);
        assert!(flags.keep_above);
        assert_eq!(flags.strip_height, STRIP_HEIGHT_REGULAR);
        assert_eq!(flags.strip_max_width, STRIP_MAX_WIDTH_DEFAULT);
        assert!(flags.check_in);
        assert_eq!(flags.check_in_every, CHECK_IN_EVERY_DEFAULT);
        assert_eq!(flags.quiet_start, QUIET_START_DEFAULT);
        assert_eq!(flags.quiet_end, QUIET_END_DEFAULT);
    }

    #[test]
    fn old_flags_turn_check_in_on_with_default_quiet_hours() {
        let flags: Flags = serde_json::from_str(r#"{"hintShown":true}"#).unwrap();
        let flags = flags.sanitized();
        assert!(flags.check_in);
        assert_eq!(flags.check_in_every, 90);
        assert_eq!(flags.quiet_start, "19:00");
        assert_eq!(flags.quiet_end, "09:00");
        let odd: Flags =
            serde_json::from_str(r#"{"checkInEvery":0,"quietStart":"25:00","quietEnd":"9:00"}"#)
                .unwrap();
        let odd = odd.sanitized();
        assert_eq!(odd.check_in_every, 90);
        assert_eq!(odd.quiet_start, "19:00");
        assert_eq!(odd.quiet_end, "09:00");
    }

    #[test]
    fn custom_check_in_interval_is_kept_within_limits() {
        assert_eq!(normalize_check_in_every(5), 5);
        assert_eq!(normalize_check_in_every(1000), CHECK_IN_EVERY_MAX);
    }

    #[test]
    fn parse_hhmm_rejects_non_ascii_without_panicking() {
        assert_eq!(parse_hhmm("19:00"), Some(19 * 60));
        assert_eq!(parse_hhmm("19:00:00"), Some(19 * 60));
        assert_eq!(parse_hhmm("12:0é"), None);
        assert_eq!(parse_hhmm("１２:００"), None);
        assert_eq!(parse_hhmm("9:00"), None);
        assert_eq!(parse_hhmm(""), None);
    }

    #[test]
    fn default_appearance_is_system_and_unknown_values_fall_back() {
        let flags = Flags::default();
        assert_eq!(flags.appearance, APPEARANCE_SYSTEM);
        assert_eq!(normalize_appearance("light"), APPEARANCE_LIGHT);
        assert_eq!(normalize_appearance("dark"), APPEARANCE_DARK);
        assert_eq!(normalize_appearance("system"), APPEARANCE_SYSTEM);
        assert_eq!(normalize_appearance("nope"), APPEARANCE_SYSTEM);
        let missing: Flags = serde_json::from_str(r#"{"hintShown":true}"#).unwrap();
        assert_eq!(missing.sanitized().appearance, APPEARANCE_SYSTEM);
        let unknown: Flags = serde_json::from_str(r#"{"appearance":"sepia"}"#).unwrap();
        assert_eq!(unknown.sanitized().appearance, APPEARANCE_SYSTEM);
    }

    #[test]
    fn old_flags_keep_the_roomy_strip_until_changed() {
        let flags: Flags = serde_json::from_str(r#"{"hintShown":true}"#).unwrap();
        let flags = flags.sanitized();
        assert_eq!(flags.strip_height, STRIP_HEIGHT_ROOMY);
        assert_eq!(flags.strip_max_width, STRIP_MAX_WIDTH_DEFAULT);
    }

    #[test]
    fn strip_size_is_clamped_to_the_hard_limits() {
        let flags: Flags =
            serde_json::from_str(r#"{"stripHeight":12,"stripMaxWidth":1200}"#).unwrap();
        let flags = flags.sanitized();
        assert_eq!(flags.strip_height, STRIP_HEIGHT_MIN);
        assert_eq!(flags.strip_max_width, STRIP_MAX_WIDTH_MAX);
        assert_eq!(clamp_strip_height(90.0), STRIP_HEIGHT_MAX);
        assert_eq!(clamp_strip_max_width(100.0), STRIP_MAX_WIDTH_MIN);
    }

    #[test]
    fn old_flags_turn_always_on_top_on_once() {
        let flags: Flags = serde_json::from_str(r#"{"keepAbove":false}"#).unwrap();
        let flags = flags.sanitized();
        assert!(flags.keep_above);
        assert_eq!(flags.settings_gen, 1);
        let kept_off: Flags =
            serde_json::from_str(r#"{"keepAbove":false,"settingsGen":1}"#).unwrap();
        assert!(!kept_off.sanitized().keep_above);
    }

    #[test]
    fn settings_round_trip_without_journal_text() {
        let dir = tempfile::tempdir().unwrap();
        let store = FlagStore::new(dir.path());
        let flags = Flags {
            masked: true,
            palette: PALETTE_MIST.into(),
            appearance: APPEARANCE_DARK.into(),
            keep_above: true,
            launch_at_login: true,
            companion_x: Some(120.0),
            companion_y: Some(80.0),
            mirror_folder: Some("/tmp/Intend".into()),
            strip_height: STRIP_HEIGHT_ROOMY,
            strip_max_width: 720.0,
            ..Flags::default()
        };
        store.save(&flags).unwrap();
        let loaded = store.load();
        assert!(loaded.masked);
        assert_eq!(loaded.palette, PALETTE_MIST);
        assert_eq!(loaded.appearance, APPEARANCE_DARK);
        assert!(loaded.keep_above);
        assert!(loaded.launch_at_login);
        assert_eq!(loaded.companion_x, Some(120.0));
        assert_eq!(loaded.strip_height, STRIP_HEIGHT_ROOMY);
        assert_eq!(loaded.strip_max_width, 720.0);
        let raw = fs::read_to_string(dir.path().join("flags.json")).unwrap();
        assert!(!raw.contains("Look up"));
        assert!(!raw.contains("thought"));
        assert!(!raw.contains("systemScheme"));
    }

    #[test]
    fn save_is_atomic_and_owner_only() {
        let dir = tempfile::tempdir().unwrap();
        let store = FlagStore::new(dir.path());
        store.save(&Flags::default()).unwrap();
        assert!(dir.path().join("flags.json").exists());
        assert!(!dir.path().join("flags.json.tmp").exists());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(dir.path().join("flags.json"))
                .unwrap()
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(mode, 0o600);
        }
    }

    #[test]
    fn concurrent_saves_do_not_race_on_the_temp_file() {
        use std::sync::Arc;
        let dir = tempfile::tempdir().unwrap();
        let store = Arc::new(FlagStore::new(dir.path()));
        let workers: Vec<_> = (0..4)
            .map(|worker| {
                let store = Arc::clone(&store);
                std::thread::spawn(move || {
                    for step in 0..10 {
                        let flags = Flags {
                            strip_height: 28.0 + ((worker + step) % 3) as f64 * 4.0,
                            ..Flags::default()
                        };
                        store.save(&flags).unwrap();
                    }
                })
            })
            .collect();
        for worker in workers {
            worker.join().unwrap();
        }
        assert!(dir.path().join("flags.json").exists());
        assert!(!dir.path().join("flags.json.tmp").exists());
        let loaded = store.load();
        assert!(loaded.strip_height >= STRIP_HEIGHT_MIN);
    }
}
