//! Dates shown on screen, in the local time zone.

use std::sync::LazyLock;

use jiff::Timestamp;
use jiff::tz::TimeZone;

/// The system time zone (`TZ`, or /etc/localtime), read once. UTC if it
/// cannot be found.
static LOCAL: LazyLock<TimeZone> = LazyLock::new(TimeZone::system);

/// Unix time `secs` as a local date: "2026-11-17".
pub fn date(secs: i64) -> String {
    format(secs, &LOCAL, "%Y-%m-%d")
}

/// Unix time `secs` as a local date and time: "2026-11-17 14:32".
pub fn date_time(secs: i64) -> String {
    format(secs, &LOCAL, "%Y-%m-%d %H:%M")
}

/// "?" for a time out of range (it never comes from the database).
fn format(secs: i64, tz: &TimeZone, fmt: &str) -> String {
    match Timestamp::from_second(secs) {
        Ok(t) => t.to_zoned_datetime(tz.clone()).strftime(fmt).to_string(),
        Err(_) => "?".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::tz;

    /// 2026-11-17 03:30:00 UTC.
    const T: i64 = 1_794_886_200;

    #[test]
    fn formats_in_the_given_zone() {
        assert_eq!(
            format(T, &TimeZone::UTC, "%Y-%m-%d %H:%M"),
            "2026-11-17 03:30"
        );
        // Five hours behind UTC it is still the day before.
        let lima = TimeZone::fixed(tz::offset(-5));
        assert_eq!(format(T, &lima, "%Y-%m-%d %H:%M"), "2026-11-16 22:30");
    }

    #[test]
    fn fixed_width() {
        assert_eq!(date(T).len(), 10);
        assert_eq!(date_time(T).len(), 16);
        assert_eq!(format(i64::MAX, &TimeZone::UTC, "%Y"), "?");
    }
}
