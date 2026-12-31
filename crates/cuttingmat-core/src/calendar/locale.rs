//! Typed, bounded Swiss Calendar string templates and strict character sanitization.
//!
//! Zero `strftime` format-string injection: all labels are built from typed enums only.

use serde::{Deserialize, Serialize};

use crate::calendar::math::Weekday;

/// Maximum permitted length (in UTF-8 scalar values) of any custom calendar label.
pub const MAX_CALENDAR_LABEL_CHARS: usize = 32;

/// Typed date-token formatting template.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum DateFormat {
    /// Inline Swiss slash-separated token: `01, Friday/`
    #[default]
    SlashInline,
}

/// Typed month heading display format.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum MonthLabel {
    /// Full single-line month title (`January`).
    #[default]
    Full,
    /// Smart portrait two-line hyphenation (`Jan-` / `uary`, `March`).
    Hyphenated,
}

/// Returns the canonical English month name for `month` (`1..=12`).
pub const fn month_name(month: u8) -> &'static str {
    match month {
        1 => "January",
        2 => "February",
        3 => "March",
        4 => "April",
        5 => "May",
        6 => "June",
        7 => "July",
        8 => "August",
        9 => "September",
        10 => "October",
        11 => "November",
        12 => "December",
        _ => "January",
    }
}

/// Returns the portrait Swiss hyphenated display split `(line1, optional_line2)`.
pub const fn month_hyphenated_lines(month: u8) -> (&'static str, Option<&'static str>) {
    match month {
        1 => ("Jan-", Some("uary")),
        2 => ("Feb-", Some("ruary")),
        3 => ("March", None),
        4 => ("April", None),
        5 => ("May", None),
        6 => ("June", None),
        7 => ("July", None),
        8 => ("Aug-", Some("ust")),
        9 => ("Sep-", Some("tember")),
        10 => ("Oct-", Some("ober")),
        11 => ("Nov-", Some("ember")),
        12 => ("Dec-", Some("ember")),
        _ => ("Jan-", Some("uary")),
    }
}

/// Returns the editorial spelled-out word for month day counts (`28..=31`).
pub const fn spelled_day_count(days: u8) -> &'static str {
    match days {
        28 => "Twenty-Eight",
        29 => "Twenty-Nine",
        30 => "Thirty",
        31 => "Thirty-One",
        _ => "Thirty",
    }
}

/// Returns the editorial spelled-out word for weekend counts (`0..=6`).
pub const fn spelled_count(count: u8) -> &'static str {
    match count {
        0 => "Zero",
        1 => "One",
        2 => "Two",
        3 => "Three",
        4 => "Four",
        5 => "Five",
        6 => "Six",
        _ => "Five",
    }
}

/// Formats `Issue XX / YYYY` using a typed template.
pub fn format_issue_badge(month: u8, year: i32) -> String {
    format!(
        "Issue {:02} / {:04}",
        month.clamp(1, 12),
        year.clamp(1970, 9999)
    )
}

/// Formats the stacked editorial month-year block (`("01-", "2027")`).
pub fn format_month_year_stack(month: u8, year: i32) -> (String, String) {
    (
        format!("{:02}-", month.clamp(1, 12)),
        format!("{:04}", year.clamp(1970, 9999)),
    )
}

/// Formats a single date-stream token using a typed [`DateFormat`] template.
pub fn format_date_token(day: u8, weekday: Weekday, format: DateFormat) -> String {
    match format {
        DateFormat::SlashInline => format!("{:02}, {}/", day.clamp(1, 31), weekday.as_name()),
    }
}

/// Strips ANSI escapes, control chars, and Unicode BiDi-override controls, then caps to 32 chars.
pub fn sanitize_calendar_label(input: &str) -> String {
    let mut out = String::with_capacity(input.len().min(MAX_CALENDAR_LABEL_CHARS * 4));
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            match chars.peek().copied() {
                Some('[') => {
                    let _ = chars.next();
                    for next in chars.by_ref() {
                        if ('@'..='~').contains(&next) {
                            break;
                        }
                    }
                }
                Some(']') => {
                    let _ = chars.next();
                    let mut prev_esc = false;
                    for next in chars.by_ref() {
                        if next == '\x07' || (prev_esc && next == '\\') {
                            break;
                        }
                        prev_esc = next == '\x1b';
                    }
                }
                _ => {}
            }
            continue;
        }
        if c.is_control()
            || matches!(
                c,
                '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{200E}' | '\u{200F}'
            )
        {
            continue;
        }
        out.push(c);
        if out.chars().count() >= MAX_CALENDAR_LABEL_CHARS {
            break;
        }
    }
    out.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hyphenation_and_sanitization_follow_rules() {
        assert_eq!(month_hyphenated_lines(1), ("Jan-", Some("uary")));
        assert_eq!(month_hyphenated_lines(3), ("March", None));
        assert_eq!(month_hyphenated_lines(12), ("Dec-", Some("ember")));
        assert_eq!(spelled_day_count(29), "Twenty-Nine");
        assert_eq!(spelled_count(5), "Five");
        assert_eq!(
            format_date_token(1, Weekday::Friday, DateFormat::SlashInline),
            "01, Friday/"
        );

        let dirty = "\x1b[31m\u{202E}Issue\x07 01\u{2066} / 2027 — EXTRA-LONG-TAIL-TEXT-1234567890";
        let clean = sanitize_calendar_label(dirty);
        assert!(!clean.contains('\x1b'));
        assert!(!clean.contains('\u{202E}'));
        assert!(!clean.contains('\u{2066}'));
        assert!(!clean.contains('\x07'));
        assert!(clean.chars().count() <= MAX_CALENDAR_LABEL_CHARS);
    }
}
