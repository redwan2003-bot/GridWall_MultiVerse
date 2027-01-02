#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]

//! Pure Rust, offline-first procedural cutting-mat wallpaper rendering engine.

pub mod calendar;
pub mod config;
pub mod edid;
pub mod encode;
pub mod geometry;
pub mod grain;
pub mod hash;
pub mod hud;
pub mod modes;
pub mod palette;
pub mod renderer;
pub mod shadow;
pub mod typography;

pub use calendar::{
    civil_from_days, compute_month_summary, day_of_year_zero_based, days_from_civil, days_in_month,
    days_in_year, format_date_token, format_issue_badge, format_month_year_stack,
    format_swiss_clock, is_leap_year, local_date_from_unix, local_datetime_from_unix,
    month_days_list, month_hyphenated_lines, month_name, next_local_midnight_utc_secs,
    parse_tzif_offset_minutes, resolve_effective_date, resolve_effective_time_hm,
    sanitize_calendar_label, spelled_count, spelled_day_count, weekend_blocks_in_month, DateFormat,
    LocalDate, MonthLabel, MonthSummary, Weekday, WeekendRule, MAX_CALENDAR_LABEL_CHARS,
    MAX_CALENDAR_YEAR, MIN_CALENDAR_YEAR,
};
pub use config::{
    AlignmentMode, AppMode, CalendarConfig, CalendarStyle, GridVariant, MatConfig,
    MeasurementSystem, OledShiftConfig, PaperGuide, RenderError, RulerPlacement, RuntimeState,
    ShadowProfile, SolarSyncConfig, VisualMode, YearProgressMode, ISO_ID1_CARD_HEIGHT_MM,
    ISO_ID1_CARD_WIDTH_MM, MAX_CANVAS_DIM, MAX_CONFIG_BYTES, MAX_CONFIG_DEPTH, MAX_RGBA_BYTES,
};
pub use edid::{
    compute_credit_card_ppi, evaluate_edid, CalibrationProfile, EdidStatus, ResolvedScale,
};
pub use encode::{encode_bmp, encode_png};
pub use geometry::{
    compute_layout, compute_oled_shift, snap_hairline, DisplayGeometry, GridLayout, RectPx,
    SafeInsets,
};
pub use grain::{build_surface_tile, fill_surface_background, grain_tile, GRAIN_TILE_SIZE};
pub use hash::{compute_solar_state, compute_state_hash, state_hash_hex, SolarState};
pub use hud::{
    composite_glass_hud_centered, render_glass_hud_premul_bgra, render_glass_hud_rgba, GlassHudInfo,
};
pub use modes::{
    render_cutting_mat_clock, render_swiss_overlay, resolve_calendar_style, ResolvedCalendarStyle,
};
pub use palette::{
    curated_palette_metadata, palette_accent_color, parse_hex_color, resolve_palette,
    swiss_palette_metadata, CustomPalette, PaletteId, PaletteMetadata, ResolvedPalette, RgbaColor,
    ThemeMode,
};
pub use renderer::{render, render_if_changed, RenderDecision, RenderOutput};
pub use shadow::apply_shadow_pass;
pub use typography::{
    embedded_font, pick_ruler_step, render_labels_and_stamp, wrap_date_tokens, DateTokenSpan,
    GlyphCache,
};

/// Crate version string.
pub fn core_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

#[cfg(test)]
mod tests {
    use super::core_version;

    #[test]
    fn exposes_version() {
        assert!(!core_version().is_empty());
    }
}
