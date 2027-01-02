//! Pure-Rust offline perpetual Gregorian calendar math (`1970-01-01`..=`9999-12-31`).
//!
//! Zero external date crates, zero network calls, zero `unwrap()`/`expect()`.

use serde::{Deserialize, Serialize};

use crate::config::{CalendarConfig, RuntimeState};

/// Minimum supported Gregorian year.
pub const MIN_CALENDAR_YEAR: i32 = 1970;
/// Maximum supported Gregorian year.
pub const MAX_CALENDAR_YEAR: i32 = 9999;

/// Days from `1970-01-01` to `9999-12-31` (exact Howard Hinnant civil epoch).
const MAX_EPOCH_DAY: i64 = 2_932_896;
const SECS_PER_DAY: i64 = 86_400;

/// Gregorian calendar date without timezone metadata.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct LocalDate {
    pub year: i32,
    pub month: u8,
    pub day: u8,
}

impl LocalDate {
    /// Creates a clamped, always-valid Gregorian date inside `1970-01-01..=9999-12-31`.
    pub fn clamped(year: i32, month: u8, day: u8) -> Self {
        let y = year.clamp(MIN_CALENDAR_YEAR, MAX_CALENDAR_YEAR);
        let m = month.clamp(1, 12);
        let max_d = days_in_month(y, m);
        let d = day.clamp(1, max_d);
        Self {
            year: y,
            month: m,
            day: d,
        }
    }

    /// Returns the weekday of this date.
    pub fn weekday(self) -> Weekday {
        weekday_from_days(days_from_civil(self.year, self.month, self.day))
    }

    /// Returns the ISO-formatted date string `YYYY-MM-DD`.
    pub fn to_iso_string(self) -> String {
        format!("{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }

    /// Returns days elapsed since `1970-01-01`.
    pub fn days_since_epoch(self) -> i64 {
        days_from_civil(self.year, self.month, self.day)
    }
}

/// ISO weekday (`Monday = 0` .. `Sunday = 6`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum Weekday {
    Monday = 0,
    Tuesday = 1,
    Wednesday = 2,
    Thursday = 3,
    Friday = 4,
    Saturday = 5,
    Sunday = 6,
}

impl Weekday {
    /// Converts `0..=6` (`Monday..=Sunday`) using Euclidean modulo.
    pub const fn from_index(idx: i64) -> Self {
        match idx.rem_euclid(7) {
            0 => Self::Monday,
            1 => Self::Tuesday,
            2 => Self::Wednesday,
            3 => Self::Thursday,
            4 => Self::Friday,
            5 => Self::Saturday,
            _ => Self::Sunday,
        }
    }

    /// Returns the `0..=6` ISO weekday index (`Monday = 0`).
    pub const fn as_index(self) -> u8 {
        self as u8
    }

    /// Returns the full English weekday name.
    pub const fn as_name(self) -> &'static str {
        match self {
            Self::Monday => "Monday",
            Self::Tuesday => "Tuesday",
            Self::Wednesday => "Wednesday",
            Self::Thursday => "Thursday",
            Self::Friday => "Friday",
            Self::Saturday => "Saturday",
            Self::Sunday => "Sunday",
        }
    }
}

/// Configurable weekend pair used for editorial weekend counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum WeekendRule {
    /// Standard international Saturday–Sunday weekend.
    #[default]
    SatSun,
    /// Bangladesh / MENA Friday–Saturday weekend.
    FriSat,
    /// Custom two-day weekend specified as ISO indices (`0 = Mon .. 6 = Sun`).
    Custom(u8, u8),
}

impl WeekendRule {
    /// Returns the normalized `(day_a, day_b)` ISO weekday indices (`0 = Mon .. 6 = Sun`).
    pub const fn as_days(self) -> (u8, u8) {
        match self {
            Self::SatSun => (5, 6),
            Self::FriSat => (4, 5),
            Self::Custom(a, b) => (a % 7, b % 7),
        }
    }

    /// Returns `true` when `wd` is part of this weekend rule.
    pub const fn is_weekend(self, wd: Weekday) -> bool {
        let (a, b) = self.as_days();
        let idx = wd.as_index();
        idx == a || idx == b
    }

    /// Returns a compact stable identifier suitable for CLI and diagnostics.
    pub const fn slug(self) -> &'static str {
        match self {
            Self::SatSun => "sat_sun",
            Self::FriSat => "fri_sat",
            Self::Custom(_, _) => "custom",
        }
    }
}

/// Deterministic summary of a single calendar month used by both renderer and CLI verification.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MonthSummary {
    pub year: i32,
    pub month: u8,
    pub issue: String,
    pub month_name: String,
    pub days_in_month: u8,
    pub days_in_year: u16,
    pub first_weekday: String,
    pub last_weekday: String,
    pub start_pct: u8,
    pub end_pct: u8,
    pub exact_year_pct: f32,
    pub weekend_count: u8,
}

/// Returns `true` if `year` is a Gregorian leap year.
pub const fn is_leap_year(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0)
}

/// Returns `366` for leap years and `365` otherwise.
pub const fn days_in_year(year: i32) -> u16 {
    if is_leap_year(year) {
        366
    } else {
        365
    }
}

/// Returns the number of days in `month` (`1..=12`) for `year`.
pub const fn days_in_month(year: i32, month: u8) -> u8 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap_year(year) {
                29
            } else {
                28
            }
        }
        _ => 30,
    }
}

/// Converts a Gregorian civil date to days since `1970-01-01` (Howard Hinnant algorithm).
pub fn days_from_civil(year: i32, month: u8, day: u8) -> i64 {
    let m = month.clamp(1, 12) as i64;
    let y_raw = year.clamp(MIN_CALENDAR_YEAR, MAX_CALENDAR_YEAR) as i64;
    let d = day.clamp(1, days_in_month(y_raw as i32, m as u8)) as i64;
    let y = y_raw - if m <= 2 { 1 } else { 0 };
    let era = y.div_euclid(400);
    let yoe = y - era * 400; // [0, 399]
    let mp = m + if m > 2 { -3 } else { 9 }; // [0, 11]
    let doy = (153 * mp + 2) / 5 + d - 1; // [0, 365]
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy; // [0, 146096]
    era * 146_097 + doe - 719_468
}

/// Converts days since `1970-01-01` to a Gregorian [`LocalDate`], clamped to `1970..=9999`.
pub fn civil_from_days(days_since_epoch: i64) -> LocalDate {
    let z = days_since_epoch.clamp(0, MAX_EPOCH_DAY) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097; // [0, 146096]
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365; // [0, 399]
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // [0, 365]
    let mp = (5 * doy + 2) / 153; // [0, 11]
    let d = doy - (153 * mp + 2) / 5 + 1; // [1, 31]
    let m = mp + if mp < 10 { 3 } else { -9 }; // [1, 12]
    let year = (y + if m <= 2 { 1 } else { 0 }) as i32;
    LocalDate::clamped(year, m as u8, d as u8)
}

/// Returns the ISO weekday for `days_since_epoch` (`1970-01-01` was Thursday = index 3).
pub const fn weekday_from_days(days_since_epoch: i64) -> Weekday {
    Weekday::from_index(days_since_epoch + 3)
}

/// Converts a UTC Unix timestamp and timezone offset (`-720..=840` minutes) to [`LocalDate`].
pub fn local_date_from_unix(unix_secs: u64, tz_offset_minutes: i32) -> LocalDate {
    let tz_secs = (tz_offset_minutes.clamp(-720, 840) as i64) * 60;
    let clamped_unix = unix_secs.min(i64::MAX as u64) as i64;
    let local_secs = clamped_unix.saturating_add(tz_secs);
    let days = local_secs.div_euclid(SECS_PER_DAY);
    civil_from_days(days)
}

/// Converts a UTC Unix timestamp and timezone offset to `(LocalDate, hour, minute, second)`.
pub fn local_datetime_from_unix(
    unix_secs: u64,
    tz_offset_minutes: i32,
) -> (LocalDate, u32, u32, u32) {
    let tz_secs = (tz_offset_minutes.clamp(-720, 840) as i64) * 60;
    let clamped_unix = unix_secs.min(i64::MAX as u64) as i64;
    let local_secs = clamped_unix.saturating_add(tz_secs);
    let days = local_secs.div_euclid(SECS_PER_DAY);
    let sod = local_secs.rem_euclid(SECS_PER_DAY);
    let hour = (sod / 3600) as u32;
    let minute = ((sod % 3600) / 60) as u32;
    let second = (sod % 60) as u32;
    (civil_from_days(days), hour, minute, second)
}

/// Computes the UTC Unix timestamp for the next local `00:00:01` strictly after `unix_secs`.
///
/// Guarantees a forward delay of at least `1` second even across hostile clock jumps or
/// 23h/25h DST transitions.
pub fn next_local_midnight_utc_secs(unix_secs: u64, tz_offset_minutes: i32) -> u64 {
    let tz_secs = (tz_offset_minutes.clamp(-720, 840) as i64) * 60;
    let clamped_unix = unix_secs.min(i64::MAX as u64) as i64;
    let local_secs = clamped_unix.saturating_add(tz_secs);
    let current_day = local_secs.div_euclid(SECS_PER_DAY);
    let next_local_target = current_day
        .saturating_add(1)
        .saturating_mul(SECS_PER_DAY)
        .saturating_add(1);
    let next_utc = next_local_target.saturating_sub(tz_secs);
    if next_utc <= clamped_unix {
        unix_secs.saturating_add(SECS_PER_DAY as u64)
    } else {
        next_utc as u64
    }
}

/// Returns 0-indexed days elapsed in `year` before `(year, month, day)`.
pub fn day_of_year_zero_based(year: i32, month: u8, day: u8) -> u16 {
    let m = month.clamp(1, 12);
    let mut sum = 0u16;
    let mut cur = 1u8;
    while cur < m {
        sum = sum.saturating_add(days_in_month(year, cur) as u16);
        cur = cur.saturating_add(1);
    }
    let d = day.clamp(1, days_in_month(year, m)) as u16;
    sum.saturating_add(d.saturating_sub(1))
}

/// Counts distinct weekend blocks touching the given `(year, month)` under `rule`.
pub fn weekend_blocks_in_month(year: i32, month: u8, rule: WeekendRule) -> u8 {
    let m = month.clamp(1, 12);
    let days = days_in_month(year, m);
    let first_wd = weekday_from_days(days_from_civil(year, m, 1)).as_index() as i64;
    let mut blocks = 0u8;
    let mut in_weekend = false;
    for day in 1..=days {
        let wd = Weekday::from_index(first_wd + (day - 1) as i64);
        let is_we = rule.is_weekend(wd);
        if is_we && !in_weekend {
            blocks = blocks.saturating_add(1);
        }
        in_weekend = is_we;
    }
    blocks
}

/// Computes all sequential `(day_1based, Weekday)` entries for a month.
pub fn month_days_list(year: i32, month: u8) -> Vec<(u8, Weekday)> {
    let m = month.clamp(1, 12);
    let days = days_in_month(year, m);
    let first_epoch = days_from_civil(year, m, 1);
    (1..=days)
        .map(|d| (d, weekday_from_days(first_epoch + (d - 1) as i64)))
        .collect()
}

/// Computes the complete [`MonthSummary`] matching `verify_calendar_dates.py`.
pub fn compute_month_summary(date: LocalDate, rule: WeekendRule) -> MonthSummary {
    let safe = LocalDate::clamped(date.year, date.month, date.day);
    let diy = days_in_year(safe.year);
    let dim = days_in_month(safe.year, safe.month);
    let first_wd = weekday_from_days(days_from_civil(safe.year, safe.month, 1));
    let last_wd = weekday_from_days(days_from_civil(safe.year, safe.month, dim));

    let start_doy = day_of_year_zero_based(safe.year, safe.month, 1) as f64;
    let end_doy = start_doy + dim as f64;
    let diy_f = diy as f64;
    let start_pct = ((start_doy / diy_f) * 100.0).floor().clamp(0.0, 100.0) as u8;
    let end_pct = ((end_doy / diy_f) * 100.0 + 0.5).floor().clamp(0.0, 100.0) as u8;

    let current_doy_1 = (day_of_year_zero_based(safe.year, safe.month, safe.day) + 1) as f64;
    let exact_year_pct = ((current_doy_1 / diy_f) * 100.0).clamp(0.0, 100.0) as f32;

    MonthSummary {
        year: safe.year,
        month: safe.month,
        issue: crate::calendar::locale::format_issue_badge(safe.month, safe.year),
        month_name: crate::calendar::locale::month_name(safe.month).to_string(),
        days_in_month: dim,
        days_in_year: diy,
        first_weekday: first_wd.as_name().to_string(),
        last_weekday: last_wd.as_name().to_string(),
        start_pct,
        end_pct,
        exact_year_pct,
        weekend_count: weekend_blocks_in_month(safe.year, safe.month, rule),
    }
}

/// Resolves the active [`LocalDate`] from `config.date_override` or `runtime.timestamp_secs`.
pub fn resolve_effective_date(config: &CalendarConfig, runtime: &RuntimeState) -> LocalDate {
    if let Some((year, month, day)) = config.date_override {
        return LocalDate::clamped(year, month, day);
    }
    local_date_from_unix(runtime.timestamp_secs, config.tz_offset_minutes)
}

/// Resolves the local `(hour, minute)` (`0..=23`, `0..=59`) from `runtime.timestamp_secs`.
pub fn resolve_effective_time_hm(config: &CalendarConfig, runtime: &RuntimeState) -> (u32, u32) {
    let (_, hour, minute, _) =
        local_datetime_from_unix(runtime.timestamp_secs, config.tz_offset_minutes);
    (hour.min(23), minute.min(59))
}

/// Formats a Swiss typographic wall clock as `("HH:MM", Option<"AM" | "PM">)`.
pub fn format_swiss_clock(
    hour24: u32,
    minute: u32,
    clock_24h: bool,
) -> (String, Option<&'static str>) {
    let h = hour24.min(23);
    let m = minute.min(59);
    if clock_24h {
        (format!("{h:02}:{m:02}"), None)
    } else {
        let (h12, meridiem) = match h {
            0 => (12, "AM"),
            1..=11 => (h, "AM"),
            12 => (12, "PM"),
            _ => (h - 12, "PM"),
        };
        (format!("{h12:02}:{m:02}"), Some(meridiem))
    }
}

fn read_be_u32(data: &[u8], offset: usize) -> Option<u32> {
    let bytes: [u8; 4] = data.get(offset..offset.checked_add(4)?)?.try_into().ok()?;
    Some(u32::from_be_bytes(bytes))
}

fn read_be_i32(data: &[u8], offset: usize) -> Option<i32> {
    let bytes: [u8; 4] = data.get(offset..offset.checked_add(4)?)?.try_into().ok()?;
    Some(i32::from_be_bytes(bytes))
}

fn read_be_i64(data: &[u8], offset: usize) -> Option<i64> {
    let bytes: [u8; 8] = data.get(offset..offset.checked_add(8)?)?.try_into().ok()?;
    Some(i64::from_be_bytes(bytes))
}

/// Parses an RFC 8536 TZif v1/v2/v3+ payload and returns the UTC offset in minutes at `unix_secs`.
///
/// Pure safe implementation using strictly checked slice indexing; returns `None` on malformed
/// headers, out-of-bounds counts, or truncated transition tables.
pub fn parse_tzif_offset_minutes(data: &[u8], unix_secs: i64) -> Option<i32> {
    if data.len() < 44 || data.get(0..4) != Some(b"TZif") {
        return None;
    }

    let v1_isut = read_be_u32(data, 20)? as usize;
    let v1_isstd = read_be_u32(data, 24)? as usize;
    let v1_leap = read_be_u32(data, 28)? as usize;
    let v1_time = read_be_u32(data, 32)? as usize;
    let v1_type = read_be_u32(data, 36)? as usize;
    let v1_char = read_be_u32(data, 40)? as usize;

    let v1_data_len = v1_time
        .checked_mul(5)?
        .checked_add(v1_type.checked_mul(6)?)?
        .checked_add(v1_char)?
        .checked_add(v1_leap.checked_mul(8)?)?
        .checked_add(v1_isstd)?
        .checked_add(v1_isut)?;

    let v2_hdr = 44usize.checked_add(v1_data_len)?;
    let use_v2 = matches!(data.get(4).copied(), Some(b'2'..=b'4'))
        && data.get(v2_hdr..v2_hdr.checked_add(4)?) == Some(b"TZif");

    let (hdr, time_size) = if use_v2 {
        (v2_hdr, 8usize)
    } else {
        (0usize, 4usize)
    };

    let timecnt = read_be_u32(data, hdr.checked_add(32)?)? as usize;
    let typecnt = read_be_u32(data, hdr.checked_add(36)?)? as usize;
    if !(1..=1024).contains(&typecnt) || timecnt > 8192 {
        return None;
    }

    let times_off = hdr.checked_add(44)?;
    let types_off = times_off.checked_add(timecnt.checked_mul(time_size)?)?;
    let ttinfo_off = types_off.checked_add(timecnt)?;
    let ttinfo_end = ttinfo_off.checked_add(typecnt.checked_mul(6)?)?;
    if ttinfo_end > data.len() {
        return None;
    }

    let read_transition = |idx: usize| -> Option<i64> {
        let off = times_off.checked_add(idx.checked_mul(time_size)?)?;
        if time_size == 8 {
            read_be_i64(data, off)
        } else {
            read_be_i32(data, off).map(i64::from)
        }
    };

    let selected_type = if timecnt == 0 || unix_secs < read_transition(0)? {
        None
    } else {
        let mut chosen = 0usize;
        for i in 0..timecnt {
            if read_transition(i)? <= unix_secs {
                chosen = i;
            } else {
                break;
            }
        }
        Some(*data.get(types_off.checked_add(chosen)?)? as usize)
    };

    let type_idx = match selected_type {
        Some(idx) => idx,
        None => {
            let mut std_idx = 0usize;
            for i in 0..typecnt {
                let is_dst =
                    *data.get(ttinfo_off.checked_add(i.checked_mul(6)?)?.checked_add(4)?)?;
                if is_dst == 0 {
                    std_idx = i;
                    break;
                }
            }
            std_idx
        }
    };

    if type_idx >= typecnt {
        return None;
    }
    let utoff_secs = read_be_i32(data, ttinfo_off.checked_add(type_idx.checked_mul(6)?)?)?;
    Some((utoff_secs / 60).clamp(-720, 840))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn civil_round_trip_and_leap_years_hold_across_2020_2040() {
        assert!(is_leap_year(2020));
        assert!(!is_leap_year(2021));
        assert!(is_leap_year(2024));
        assert!(is_leap_year(2028));
        assert!(!is_leap_year(2100));
        assert!(is_leap_year(2000));
        assert_eq!(days_in_month(2028, 2), 29);
        assert_eq!(days_in_month(2027, 2), 28);
        assert_eq!(weekday_from_days(0), Weekday::Thursday);

        // 2027-01-01 is Friday; 2027-01-31 is Sunday; 5 Sat-Sun weekends.
        let jan27 = LocalDate::clamped(2027, 1, 1);
        let summary = compute_month_summary(jan27, WeekendRule::SatSun);
        assert_eq!(summary.first_weekday, "Friday");
        assert_eq!(summary.last_weekday, "Sunday");
        assert_eq!(summary.days_in_month, 31);
        assert_eq!(summary.start_pct, 0);
        assert_eq!(summary.end_pct, 8);
        assert_eq!(summary.weekend_count, 5);

        for year in 2020..=2040 {
            let mut prev_end = 0u8;
            for month in 1..=12 {
                let dim = days_in_month(year, month);
                let d1 = LocalDate::clamped(year, month, 1);
                let days = d1.days_since_epoch();
                assert_eq!(civil_from_days(days), d1);

                let dl = LocalDate::clamped(year, month, dim);
                assert_eq!(civil_from_days(dl.days_since_epoch()), dl);

                let s = compute_month_summary(d1, WeekendRule::SatSun);
                assert!(s.start_pct <= s.end_pct);
                assert!(s.start_pct >= prev_end.saturating_sub(1));
                prev_end = s.end_pct;
            }
            assert_eq!(prev_end, 100);
        }
    }

    #[test]
    fn hostile_dates_clamp_safely_without_panic() {
        let low = civil_from_days(i64::MIN);
        assert_eq!(low, LocalDate::clamped(1970, 1, 1));
        let high = civil_from_days(i64::MAX);
        assert_eq!(high, LocalDate::clamped(9999, 12, 31));
        assert_eq!(local_date_from_unix(0, 0), LocalDate::clamped(1970, 1, 1));
        assert_eq!(
            local_date_from_unix(u64::MAX, 840),
            LocalDate::clamped(9999, 12, 31)
        );
        let feb_clamp = LocalDate::clamped(2027, 2, 31);
        assert_eq!(feb_clamp.day, 28);
    }

    #[test]
    fn next_midnight_advances_strictly_forward() {
        // 2027-01-31 23:55:00 UTC -> next local 00:00:01 UTC is 301s later.
        let t = (days_from_civil(2027, 1, 31) * SECS_PER_DAY + 23 * 3600 + 55 * 60) as u64;
        let next = next_local_midnight_utc_secs(t, 0);
        assert_eq!(next - t, 301);
        assert_eq!(
            local_date_from_unix(next, 0),
            LocalDate::clamped(2027, 2, 1)
        );

        // Timezone +06:00 (Dhaka): 2027-01-31 17:59:59 UTC == 2027-01-31 23:59:59 +06:00
        let t_utc = (days_from_civil(2027, 1, 31) * SECS_PER_DAY + 17 * 3600 + 59 * 60 + 59) as u64;
        let next_dhaka = next_local_midnight_utc_secs(t_utc, 360);
        assert_eq!(next_dhaka - t_utc, 2);
        assert_eq!(
            local_date_from_unix(next_dhaka, 360),
            LocalDate::clamped(2027, 2, 1)
        );
    }

    #[test]
    fn parses_synthetic_tzif_v2_and_rejects_malformed_data() {
        let mut buf = Vec::new();
        // V1 header: 0 transitions, 1 type (+360 min = +21600 s), 4 abbr chars ("+06\0")
        buf.extend_from_slice(b"TZif2");
        buf.extend_from_slice(&[0u8; 15]);
        for count in [0u32, 0, 0, 0, 1, 4] {
            buf.extend_from_slice(&count.to_be_bytes());
        }
        buf.extend_from_slice(&21_600i32.to_be_bytes());
        buf.push(0); // is_dst
        buf.push(0); // abbr index
        buf.extend_from_slice(b"+06\0");

        // V2 header: 2 transitions, 2 types (STD=-300m, DST=-240m), 8 abbr chars
        let t_spring: i64 = 1_804_921_200; // 2027-03-14 07:00:00 UTC
        let t_fall: i64 = 1_825_567_200; // 2027-11-07 06:00:00 UTC
        buf.extend_from_slice(b"TZif2");
        buf.extend_from_slice(&[0u8; 15]);
        for count in [0u32, 0, 0, 2, 2, 8] {
            buf.extend_from_slice(&count.to_be_bytes());
        }
        buf.extend_from_slice(&t_spring.to_be_bytes());
        buf.extend_from_slice(&t_fall.to_be_bytes());
        buf.push(1); // at t_spring -> DST (-240)
        buf.push(0); // at t_fall -> STD (-300)
        buf.extend_from_slice(&(-18_000i32).to_be_bytes());
        buf.extend_from_slice(&[0, 0]);
        buf.extend_from_slice(&(-14_400i32).to_be_bytes());
        buf.extend_from_slice(&[1, 4]);
        buf.extend_from_slice(b"EST\0EDT\0");

        assert_eq!(parse_tzif_offset_minutes(&buf, t_spring - 10), Some(-300));
        assert_eq!(parse_tzif_offset_minutes(&buf, t_spring), Some(-240));
        assert_eq!(parse_tzif_offset_minutes(&buf, t_fall), Some(-300));

        // Malformed / truncated buffers return None cleanly.
        assert_eq!(parse_tzif_offset_minutes(b"", 0), None);
        assert_eq!(parse_tzif_offset_minutes(b"NOT_TZIF", 0), None);
        assert_eq!(parse_tzif_offset_minutes(&buf[..40], 0), None);
        assert_eq!(parse_tzif_offset_minutes(&buf[..buf.len() - 10], 0), None);
    }

    #[test]
    fn swiss_clock_formats_12h_24h_and_tz_offsets() {
        assert_eq!(
            format_swiss_clock(0, 0, false),
            ("12:00".to_string(), Some("AM"))
        );
        assert_eq!(format_swiss_clock(0, 0, true), ("00:00".to_string(), None));
        assert_eq!(
            format_swiss_clock(12, 5, false),
            ("12:05".to_string(), Some("PM"))
        );
        assert_eq!(format_swiss_clock(12, 5, true), ("12:05".to_string(), None));
        assert_eq!(
            format_swiss_clock(19, 34, false),
            ("07:34".to_string(), Some("PM"))
        );
        assert_eq!(
            format_swiss_clock(19, 34, true),
            ("19:34".to_string(), None)
        );

        // 2027-01-31 13:34:00 UTC == 19:34 +06:00
        let ts = (days_from_civil(2027, 1, 31) * SECS_PER_DAY + 13 * 3600 + 34 * 60) as u64;
        let cal = CalendarConfig {
            tz_offset_minutes: 360,
            ..CalendarConfig::default()
        };
        let rt = RuntimeState {
            timestamp_secs: ts,
            ..RuntimeState::default()
        };
        assert_eq!(resolve_effective_time_hm(&cal, &rt), (19, 34));
    }
}
