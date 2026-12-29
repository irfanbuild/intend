use chrono::{Datelike, Duration, Local, NaiveDate, Timelike};

pub fn now_ms() -> i64 {
    Local::now().timestamp_millis()
}

pub fn offset_minutes() -> i32 {
    Local::now().offset().local_minus_utc() / 60
}

pub fn today() -> String {
    Local::now().format("%Y-%m-%d").to_string()
}

pub fn is_iso_day(value: &str) -> bool {
    NaiveDate::parse_from_str(value, "%Y-%m-%d").is_ok()
}

pub fn format_day_label(iso: &str, today: &str) -> String {
    match NaiveDate::parse_from_str(iso, "%Y-%m-%d") {
        Ok(date) => {
            let same_year = NaiveDate::parse_from_str(today, "%Y-%m-%d")
                .map(|current| current.year() == date.year())
                .unwrap_or(false);
            if same_year {
                date.format("%A, %-d %B").to_string()
            } else {
                date.format("%A, %-d %B %Y").to_string()
            }
        }
        Err(_) => iso.to_string(),
    }
}

/// Time of day for a thought, or empty when it was added to another day
/// (for example a past or future day edited today).
pub fn format_clock(local_day: &str, captured_ms: i64, offset_minutes: i32) -> String {
    let Some(utc) = chrono::DateTime::from_timestamp_millis(captured_ms) else {
        return String::new();
    };
    let local = utc + Duration::minutes(i64::from(offset_minutes));
    if local.format("%Y-%m-%d").to_string() != local_day {
        return String::new();
    }
    format!("{:02}:{:02}", local.hour(), local.minute())
}

#[allow(dead_code)]
pub fn weekday_possessive(iso: &str) -> String {
    match NaiveDate::parse_from_str(iso, "%Y-%m-%d") {
        Ok(date) => format!(
            "{}'S INTENTION",
            date.format("%A").to_string().to_uppercase()
        ),
        Err(_) => "TODAY'S INTENTION".into(),
    }
}

#[allow(dead_code)]
pub fn year_of(iso: &str) -> i32 {
    NaiveDate::parse_from_str(iso, "%Y-%m-%d")
        .map(|d| d.year())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn day_label_shows_the_year_only_outside_the_current_year() {
        assert_eq!(
            format_day_label("2026-12-29", "2026-12-29"),
            "Tuesday, 29 December"
        );
        assert_eq!(
            format_day_label("2025-12-29", "2026-12-29"),
            "Monday, 29 December 2025"
        );
        assert_eq!(
            format_day_label("2027-01-01", "2026-12-29"),
            "Friday, 1 January 2027"
        );
        assert_eq!(format_day_label("not-a-day", "2026-12-29"), "not-a-day");
    }

    #[test]
    fn clock_hides_a_time_captured_on_another_day() {
        let captured = 1_798_468_510_000i64;
        let day = "2026-12-28";
        assert_eq!(format_clock(day, captured, 480), "22:35");
        assert_eq!(format_clock("2026-12-27", captured, 480), "");
    }
}
