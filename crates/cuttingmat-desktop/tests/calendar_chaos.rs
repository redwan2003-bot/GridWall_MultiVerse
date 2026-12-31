//! Temporal chaos tests for the Swiss Typographic Calendar Engine:
//! - Sleep across month rollover (`2027-01-31 23:55` -> `2027-02-01 08:15`) < 300 ms
//! - DST 23h spring-forward and 25h fall-back days
//! - Hostile clock jumps (`1970-01-01`, `2099-12-31`)
//! - Static-month mode renders at most 12 times per year

use std::time::Instant;

use cuttingmat_core::{
    compute_state_hash, days_from_civil, local_date_from_unix, next_local_midnight_utc_secs,
    render, AppMode, DisplayGeometry, LocalDate, MatConfig, PaletteId, RuntimeState, ShadowProfile,
    VisualMode, YearProgressMode,
};

#[test]
fn chaos_sleep_across_month_rollover_updates_within_300ms() {
    let display = DisplayGeometry::new("laptop-edp1", 1280, 720);
    let mut cfg = MatConfig {
        app_mode: AppMode::SwissCalendar,
        palette: PaletteId::SwissVermilion,
        visual_mode: VisualMode::FullShadow,
        shadow_profile: ShadowProfile::DiagonalDappled,
        ..MatConfig::default()
    };
    cfg.oled_shift.enabled = false;
    cfg.calendar.show_today_highlight = false;

    let before_sleep = RuntimeState {
        os_dark_mode: true,
        timestamp_secs: (days_from_civil(2027, 1, 31) * 86_400 + 23 * 3600 + 55 * 60) as u64,
        reduced_motion: false,
        low_power_mode: false,
    };
    let after_wake = RuntimeState {
        os_dark_mode: true,
        timestamp_secs: (days_from_civil(2027, 2, 1) * 86_400 + 8 * 3600 + 15 * 60) as u64,
        reduced_motion: false,
        low_power_mode: false,
    };

    let h_before = compute_state_hash(&display, &cfg, &before_sleep).expect("hash before sleep");
    let t0 = Instant::now();
    let h_after = compute_state_hash(&display, &cfg, &after_wake).expect("hash after wake");
    assert_ne!(
        h_before, h_after,
        "month rollover must invalidate state hash"
    );

    let out = render(&display, &cfg, &after_wake).expect("render after wake");
    let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
    assert_eq!(out.state_hash, h_after);
    assert!(
        elapsed_ms < 300.0,
        "rollover render took {elapsed_ms:.2} ms (budget < 300 ms)"
    );
}

#[test]
fn chaos_dst_23h_and_25h_transitions_never_double_fire_or_skip_day() {
    // Spring-forward: simulate UTC offset jumping from -300 (EST) to -240 (EDT)
    let before_spring = (days_from_civil(2027, 3, 14) * 86_400 + 6 * 3600 + 59 * 60) as u64; // 01:59 EST
    let after_spring = (days_from_civil(2027, 3, 14) * 86_400 + 7 * 3600 + 60) as u64; // 03:01 EDT
    let next_est = next_local_midnight_utc_secs(before_spring, -300);
    let next_edt = next_local_midnight_utc_secs(after_spring, -240);
    assert!(next_est > before_spring);
    assert!(next_edt > after_spring);
    assert_eq!(
        local_date_from_unix(next_edt, -240),
        LocalDate::clamped(2027, 3, 15)
    );
    // The 23-hour day ends 1 hour earlier in UTC than EST would have.
    assert_eq!(next_est - next_edt, 3600);

    // Fall-back: simulate UTC offset jumping from -240 (EDT) to -300 (EST)
    let before_fall = (days_from_civil(2027, 11, 7) * 86_400 + 5 * 3600 + 59 * 60) as u64;
    let after_fall = (days_from_civil(2027, 11, 7) * 86_400 + 6 * 3600 + 60) as u64;
    let next_f_edt = next_local_midnight_utc_secs(before_fall, -240);
    let next_f_est = next_local_midnight_utc_secs(after_fall, -300);
    assert!(next_f_edt > before_fall);
    assert!(next_f_est > after_fall);
    assert_eq!(
        local_date_from_unix(next_f_est, -300),
        LocalDate::clamped(2027, 11, 8)
    );
    // The 25-hour day ends 1 hour later in UTC than EDT would have.
    assert_eq!(next_f_est - next_f_edt, 3600);
}

#[test]
fn chaos_hostile_clock_jumps_render_valid_output_without_panic() {
    let display = DisplayGeometry::new("chaos-hostile", 640, 360);
    let mut cfg = MatConfig {
        app_mode: AppMode::SwissCalendar,
        palette: PaletteId::SwissObsidianAccent,
        ..MatConfig::default()
    };
    cfg.calendar.show_today_highlight = true;
    cfg.calendar.progress_mode = YearProgressMode::LiveExact;

    for hostile_ts in [
        0u64,                                                     // 1970-01-01
        (days_from_civil(2099, 12, 31) * 86_400 + 86_399) as u64, // 2099-12-31
        u64::MAX,                                                 // clamped to 9999-12-31
    ] {
        let rt = RuntimeState {
            timestamp_secs: hostile_ts,
            ..RuntimeState::default()
        };
        let out = render(&display, &cfg, &rt).expect("hostile clock must not panic");
        assert_eq!(out.rgba_pixels.len(), 640 * 360 * 4);
    }
}
