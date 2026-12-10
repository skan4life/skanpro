//! The wall clock's days and hours from Unix seconds and the offset the
//! system gives (D-170: the history panel groups pages by day and says
//! when each was seen). No time-zone tables: the offset of now is used for
//! the whole list, which is off by an hour at most for a page seen across a
//! change to or from summer time.

/// The local day a moment falls on, counted from 1970-01-01.
pub fn day(unix: u64, offset: i64) -> i64 {
    (unix as i64 + offset).div_euclid(86_400)
}

/// The local hour and minute of a moment.
pub fn hour_minute(unix: u64, offset: i64) -> (u32, u32) {
    let s = (unix as i64 + offset).rem_euclid(86_400);
    ((s / 3600) as u32, (s % 3600 / 60) as u32)
}

/// The weekday of a day: 0 is Monday, 6 is Sunday (1970-01-01 was a
/// Thursday).
pub fn weekday(day: i64) -> u32 {
    (day + 3).rem_euclid(7) as u32
}

/// Year, month (1 to 12) and day of the month of a day (Howard Hinnant's
/// `civil_from_days`).
pub fn civil(day: i64) -> (i64, u32, u32) {
    let z = day + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// The day of a date (the other way round, `days_from_civil`).
pub fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let m = i64::from(m);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + i64::from(d) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The offset between two readings of the same moment, local and UTC,
/// given as date and time of day: what the system's clock is ahead of UTC,
/// in seconds, to the nearest quarter hour (the readings may straddle a
/// second).
pub fn offset_between(local: (i64, u32, u32, u32, u32, u32), utc: (i64, u32, u32, u32, u32, u32)) -> i64 {
    let secs = |(y, mo, d, h, mi, s): (i64, u32, u32, u32, u32, u32)| days_from_civil(y, mo, d) * 86_400 + i64::from(h * 3600 + mi * 60 + s);
    let raw = secs(local) - secs(utc);
    (raw as f64 / 900.0).round() as i64 * 900
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_and_dates_go_both_ways() {
        assert_eq!(civil(0), (1970, 1, 1));
        assert_eq!(weekday(0), 3, "a Thursday");
        // 2026-12-09 was a Wednesday.
        let d = days_from_civil(2026, 12, 9);
        assert_eq!(civil(d), (2026, 12, 9));
        assert_eq!(weekday(d), 2);
        assert_eq!(civil(days_from_civil(2024, 2, 29)), (2024, 2, 29));
        for day in [-1000, -1, 0, 59, 60, 10_957, 20_796, 100_000] {
            let (y, m, dd) = civil(day);
            assert_eq!(days_from_civil(y, m, dd), day);
        }
    }

    #[test]
    fn the_offset_moves_the_day_and_the_hour() {
        // 2026-12-09 23:30 UTC is already the 10th in Berlin (UTC+1).
        let unix = (days_from_civil(2026, 12, 9) * 86_400 + 23 * 3600 + 30 * 60) as u64;
        assert_eq!(civil(day(unix, 0)), (2026, 12, 9));
        assert_eq!(civil(day(unix, 3600)), (2026, 12, 10));
        assert_eq!(hour_minute(unix, 3600), (0, 30));
        // Vietnam, UTC+7.
        assert_eq!(hour_minute(unix, 7 * 3600), (6, 30));
        // West of Greenwich, the day before.
        assert_eq!(civil(day(unix - 23 * 3600, -5 * 3600)), (2026, 12, 9 - 1));
    }

    #[test]
    fn the_offset_is_read_from_two_clocks() {
        assert_eq!(offset_between((2026, 12, 10, 0, 30, 0), (2026, 12, 9, 23, 30, 0)), 3600);
        assert_eq!(offset_between((2026, 12, 10, 6, 30, 1), (2026, 12, 9, 23, 30, 0)), 7 * 3600);
        assert_eq!(offset_between((2026, 12, 9, 18, 30, 0), (2026, 12, 9, 23, 30, 0)), -5 * 3600);
        // India, half an hour.
        assert_eq!(offset_between((2026, 12, 10, 5, 0, 0), (2026, 12, 9, 23, 30, 0)), 5 * 3600 + 1800);
    }
}
