//! Pure-Rust offline perpetual Gregorian calendar math and typed locale formatting.

pub mod locale;
pub mod math;

pub use locale::{
    format_date_token, format_issue_badge, format_month_year_stack, month_hyphenated_lines,
    month_name, sanitize_calendar_label, spelled_count, spelled_day_count, DateFormat, MonthLabel,
    MAX_CALENDAR_LABEL_CHARS,
};
pub use math::{
    civil_from_days, compute_month_summary, day_of_year_zero_based, days_from_civil, days_in_month,
    days_in_year, format_swiss_clock, is_leap_year, local_date_from_unix, local_datetime_from_unix,
    month_days_list, next_local_midnight_utc_secs, parse_tzif_offset_minutes,
    resolve_effective_date, resolve_effective_time_hm, weekend_blocks_in_month, LocalDate,
    MonthSummary, Weekday, WeekendRule, MAX_CALENDAR_YEAR, MIN_CALENDAR_YEAR,
};
