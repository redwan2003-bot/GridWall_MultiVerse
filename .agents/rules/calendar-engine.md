---
trigger: model_decision
description: Apply when editing Swiss Typographic Calendar math, locale strings, line wrapping, Swiss layout rendering, or temporal midnight/timezone/wake sync triggers.
---

# Swiss Typographic Calendar Engine Rules

1. **100% Offline Perpetual Math:** Compute all dates, leap years, weekday names, weekend counts, and year-completion percentages strictly from local OS wall-clock time using pure Rust arithmetic (`1970–9999`). Zero network NTP or external calendar API calls.
2. **Zero Panics on Date Arithmetic:** Maintain `#![forbid(unsafe_code)]` and `#![deny(clippy::unwrap_used, clippy::expect_used)]` across `cuttingmat-core`. Gracefully handle leap years (`2028-02-29`), DST 23h/25h transitions, negative/backward clock jumps, and boundary clamps (`1970-01-01` .. `9999-12-31`).
3. **Mandatory Safe-Area Clearance:** The bottom-left inline date stream MUST sit at least `max(safe_insets.bottom, 24px)` above the taskbar/dock; portrait mobile titles MUST clear the Lock Screen clock and Dynamic Island/cutout top inset.
4. **Hard Text & Glyph Bounds:** Clamp rendered font sizes to `8.0..=420.0 px`, cap custom locale/label strings to `<= 32` UTF-8 scalar values, and strip control, ANSI, and Unicode BiDi-override characters (`U+202A..=U+202E`, `U+2066..=U+2069`) before rasterization.
5. **Zero Format-String Injection:** Never pass user-editable strings into `strftime`-style formatters; use typed enum templates only (`DateFormat::SlashInline`, `MonthLabel::Full`, `MonthLabel::Hyphenated`).
6. **Temporal State Hashing:** Include `active_mode`, `calendar_config`, `local_year`, `local_month`, `weekend_rule`, and `local_day` (strictly when `today_highlight == true`) in the `blake3` fingerprint so static-month mode renders at most 12 times/year.
7. **Zero Calendar/Location Permissions:** Never request `READ_CALENDAR`, `EKEventStore`, or location permissions on any platform.
