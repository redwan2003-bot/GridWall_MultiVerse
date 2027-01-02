use crate::calendar::math::resolve_effective_date;
use crate::config::{
    AppMode, MatConfig, RenderError, RuntimeState, SolarSyncConfig, YearProgressMode,
};
use crate::geometry::{validate_display, DisplayGeometry};
use crate::palette::{resolve_palette, PaletteId};

const HASH_DOMAIN: &[u8] = b"gridmat-core-render-v1";

/// Purely analytical solar state for directional shadow angle and ambient warmth.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SolarState {
    pub azimuth_deg: f32,
    pub elevation_deg: f32,
    pub warmth: f32,
    pub bucket: u64,
}

/// Computes deterministic offline solar position and golden-hour warmth.
///
/// Returns `None` when solar sync is disabled or `reduced_motion` is active.
pub fn compute_solar_state(solar: &SolarSyncConfig, runtime: &RuntimeState) -> Option<SolarState> {
    if !solar.enabled || runtime.reduced_motion {
        return None;
    }

    let interval = solar.interval_secs.max(60);
    let bucket = runtime.timestamp_secs / interval;
    let tz_secs = (solar.tz_offset_minutes.clamp(-720, 840) as i64) * 60;
    let local_secs = (bucket.saturating_mul(interval) as i64).saturating_add(tz_secs);
    let secs_in_day = local_secs.rem_euclid(86_400) as f64;
    let local_hour = secs_in_day / 3600.0;
    let day_of_year = local_secs.div_euclid(86_400).rem_euclid(365) as f64 + 1.0;

    let lat_rad = solar.latitude_deg.clamp(-66.5, 66.5).to_radians();
    let decl_rad =
        23.44_f64.to_radians() * ((360.0 / 365.0) * (day_of_year - 81.0)).to_radians().sin();
    let hour_angle_rad = (15.0 * (local_hour - 12.0)).to_radians();

    let sin_el = (lat_rad.sin() * decl_rad.sin()
        + lat_rad.cos() * decl_rad.cos() * hour_angle_rad.cos())
    .clamp(-1.0, 1.0);
    let el_rad = sin_el.asin();
    let elevation_deg = el_rad.to_degrees() as f32;

    let cos_el = el_rad.cos().max(1e-4);
    let cos_lat = lat_rad.cos().max(1e-4);
    let sin_az = (-decl_rad.cos() * hour_angle_rad.sin() / cos_el).clamp(-1.0, 1.0);
    let cos_az = ((decl_rad.sin() - lat_rad.sin() * sin_el) / (cos_lat * cos_el)).clamp(-1.0, 1.0);
    let azimuth_deg = sin_az.atan2(cos_az).to_degrees().rem_euclid(360.0) as f32;

    let warmth = if elevation_deg >= -6.0 {
        let t = ((elevation_deg + 6.0) / 56.0).clamp(0.0, 1.0);
        (1.0 - t).powf(1.4).clamp(0.0, 1.0)
    } else {
        0.0
    };

    Some(SolarState {
        azimuth_deg,
        elevation_deg,
        warmth,
        bucket,
    })
}

/// Computes the canonical `blake3` hash of all effective render inputs.
///
/// Raw timestamps are folded into effective OLED shift and solar state buckets so
/// advancing time inside the same bucket yields a cache hit.
pub fn compute_state_hash(
    display: &DisplayGeometry,
    config: &MatConfig,
    runtime: &RuntimeState,
) -> Result<[u8; 32], RenderError> {
    let _ = validate_display(display)?;
    let cfg = config.clamped();
    let palette_id = cfg.active_palette(runtime.os_dark_mode);
    let resolved_palette = resolve_palette(palette_id)?;

    let mut hasher = blake3::Hasher::new();
    hasher.update(HASH_DOMAIN);

    // Effective display attributes
    hasher.update(display.anonymized_id().as_bytes());
    hasher.update(&display.width_px.to_le_bytes());
    hasher.update(&display.height_px.to_le_bytes());
    hasher.update(&display.scale_factor.to_bits().to_le_bytes());
    hash_opt_f64(&mut hasher, display.edid_width_mm);
    hash_opt_f64(&mut hasher, display.edid_height_mm);
    hasher.update(&display.safe_insets.top.to_le_bytes());
    hasher.update(&display.safe_insets.right.to_le_bytes());
    hasher.update(&display.safe_insets.bottom.to_le_bytes());
    hasher.update(&display.safe_insets.left.to_le_bytes());
    hash_opt_f64(&mut hasher, display.dpi_override);
    hasher.update(&[u8::from(display.is_oled)]);

    // Resolved active palette colors
    for c in [
        resolved_palette.surface,
        resolved_palette.minor,
        resolved_palette.major,
        resolved_palette.border,
        resolved_palette.guide,
        resolved_palette.text,
        resolved_palette.shadow_tint,
    ] {
        hasher.update(&[c.r, c.g, c.b, c.a]);
    }
    hasher.update(&[palette_tag(palette_id)]);

    // Effective visual/layout settings
    hasher.update(&[
        cfg.visual_mode as u8,
        cfg.shadow_profile as u8,
        cfg.alignment_mode as u8,
        cfg.grid_variant as u8,
        cfg.measurement_system as u8,
        cfg.ruler_placement as u8,
        u8::from(cfg.show_micro_ticks),
        u8::from(cfg.show_angle_guides),
        u8::from(cfg.show_center_crosshair),
        u8::from(cfg.debug_overlay),
    ]);
    hasher.update(&cfg.shadow_angle_deg.to_bits().to_le_bytes());
    hasher.update(&cfg.shadow_softness.to_bits().to_le_bytes());
    hasher.update(&cfg.shadow_opacity.to_bits().to_le_bytes());
    hasher.update(&cfg.grain_opacity.to_bits().to_le_bytes());
    hasher.update(&cfg.target_cell_px.to_le_bytes());
    hasher.update(&cfg.user_padding_px.to_le_bytes());
    hasher.update(&(cfg.paper_guides.len() as u32).to_le_bytes());
    for g in &cfg.paper_guides {
        hasher.update(&[*g as u8]);
    }
    match &cfg.corner_stamp {
        Some(s) => {
            hasher.update(&[1]);
            hasher.update(&(s.len() as u32).to_le_bytes());
            hasher.update(s.as_bytes());
        }
        None => {
            hasher.update(&[0]);
        }
    }
    hash_opt_f64(&mut hasher, cfg.calibration.map(|c| c.credit_card_width_px));

    // Effective time-dependent outputs (bucketed, frozen under reduced motion/low power)
    let layout = crate::geometry::compute_layout(display, &cfg, runtime)?;
    hasher.update(&layout.oled_shift_x.to_le_bytes());
    hasher.update(&layout.oled_shift_y.to_le_bytes());

    match compute_solar_state(&cfg.solar_sync, runtime) {
        Some(s) => {
            hasher.update(&[1]);
            hasher.update(&s.azimuth_deg.to_bits().to_le_bytes());
            hasher.update(&s.elevation_deg.to_bits().to_le_bytes());
            hasher.update(&s.warmth.to_bits().to_le_bytes());
            hasher.update(&s.bucket.to_le_bytes());
        }
        None => {
            hasher.update(&[0]);
        }
    }

    // Only alter the canonical byte stream when opted in so default golden hashes stay pinned.
    if cfg.dpi_aware_chrome {
        hasher.update(&[0xDC, 1]);
    }

    // Domain-tagged calendar state: untouched for CuttingMat mode so existing golden hashes match.
    if cfg.app_mode != AppMode::CuttingMat {
        let date = resolve_effective_date(&cfg.calendar, runtime);
        let (wa, wb) = cfg.calendar.weekend_rule.as_days();
        hasher.update(b"gridmat-cal-v1");
        hasher.update(&[
            cfg.app_mode as u8,
            cfg.calendar.style as u8,
            wa,
            wb,
            u8::from(cfg.calendar.show_today_highlight),
            u8::from(cfg.calendar.show_date_stream_on_tablet),
            cfg.calendar.progress_mode as u8,
        ]);
        hasher.update(&date.year.to_le_bytes());
        hasher.update(&[date.month]);
        if cfg.calendar.show_today_highlight
            || cfg.calendar.progress_mode == YearProgressMode::LiveExact
        {
            hasher.update(&[date.day]);
        }
    }

    // Domain-tagged wall-clock state: omitted when disabled so all 12 golden hashes stay pinned.
    if cfg.calendar.show_clock {
        let date = resolve_effective_date(&cfg.calendar, runtime);
        let (hour, minute) =
            crate::calendar::math::resolve_effective_time_hm(&cfg.calendar, runtime);
        hasher.update(b"gridmat-clock-v1");
        hasher.update(&[
            u8::from(cfg.calendar.clock_24h),
            date.month,
            date.day,
            hour as u8,
            minute as u8,
        ]);
        hasher.update(&date.year.to_le_bytes());
    }

    Ok(*hasher.finalize().as_bytes())
}

/// Formats a 32-byte state hash as a 64-character lowercase hex string.
pub fn state_hash_hex(hash: &[u8; 32]) -> String {
    let mut out = String::with_capacity(64);
    for b in hash {
        use std::fmt::Write;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

fn hash_opt_f64(hasher: &mut blake3::Hasher, value: Option<f64>) {
    match value {
        Some(v) => {
            hasher.update(&[1]);
            let norm = if v == 0.0 { 0.0f64 } else { v };
            hasher.update(&norm.to_bits().to_le_bytes());
        }
        None => {
            hasher.update(&[0]);
        }
    }
}

fn palette_tag(id: &PaletteId) -> u8 {
    match id {
        PaletteId::ClassicCraftGreen => 0,
        PaletteId::MatteCharcoal => 1,
        PaletteId::WarmStudioCream => 2,
        PaletteId::DraftingSlateBlue => 3,
        PaletteId::TerracottaClay => 4,
        PaletteId::SwissVermilion => 6,
        PaletteId::SwissForestGreen => 7,
        PaletteId::SwissObsidianAccent => 8,
        PaletteId::SwissOledBlack => 9,
        PaletteId::Custom(_) => 5,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn solar_sync_is_deterministic_and_freezes_on_reduced_motion() {
        let solar = SolarSyncConfig {
            enabled: true,
            latitude_deg: 37.77,
            tz_offset_minutes: -480,
            interval_secs: 1800,
        };
        let rt1 = RuntimeState {
            timestamp_secs: 1_700_000_000,
            ..RuntimeState::default()
        };
        let rt2 = RuntimeState {
            timestamp_secs: 1_700_000_000,
            ..RuntimeState::default()
        };
        let frozen = RuntimeState {
            timestamp_secs: 1_700_000_000,
            reduced_motion: true,
            ..RuntimeState::default()
        };
        assert_eq!(
            compute_solar_state(&solar, &rt1),
            compute_solar_state(&solar, &rt2)
        );
        assert!(compute_solar_state(&solar, &rt1).is_some());
        assert_eq!(compute_solar_state(&solar, &frozen), None);
        assert_eq!(compute_solar_state(&SolarSyncConfig::default(), &rt1), None);
    }

    #[test]
    fn state_hash_ignores_same_bucket_timestamps_and_detects_changes() {
        let d = DisplayGeometry::new("DP-1", 1920, 1080);
        let cfg = MatConfig::default();
        let rt1 = RuntimeState {
            timestamp_secs: 1800 * 10 + 5,
            ..RuntimeState::default()
        };
        let rt2 = RuntimeState {
            timestamp_secs: 1800 * 10 + 1700,
            ..RuntimeState::default()
        };
        let h1 = compute_state_hash(&d, &cfg, &rt1).ok();
        let h2 = compute_state_hash(&d, &cfg, &rt2).ok();
        assert_eq!(h1, h2);
        if let Some(bytes) = h1 {
            assert_eq!(state_hash_hex(&bytes).len(), 64);
        }

        let mut cfg2 = cfg.clone();
        cfg2.target_cell_px = 48;
        let h3 = compute_state_hash(&d, &cfg2, &rt1).ok();
        assert_ne!(h1, h3);
    }

    #[test]
    fn swiss_calendar_static_month_changes_hash_only_twelve_times_per_year() {
        let d = DisplayGeometry::new("DP-1", 1920, 1080);
        let mut cfg = MatConfig {
            app_mode: AppMode::SwissCalendar,
            palette: PaletteId::SwissVermilion,
            ..MatConfig::default()
        };
        cfg.oled_shift.enabled = false;
        cfg.calendar.show_today_highlight = false;
        cfg.calendar.progress_mode = YearProgressMode::MonthlyRange;

        let mut distinct = std::collections::HashSet::new();
        let jan1 = crate::calendar::math::days_from_civil(2027, 1, 1);
        for offset in 0..365 {
            let rt = RuntimeState {
                timestamp_secs: ((jan1 + offset) * 86_400 + 43_200) as u64,
                ..RuntimeState::default()
            };
            if let Ok(h) = compute_state_hash(&d, &cfg, &rt) {
                distinct.insert(h);
            }
        }
        assert_eq!(
            distinct.len(),
            12,
            "static month mode must render at most 12 times/year"
        );

        // Enabling today highlight changes hash once per day.
        cfg.calendar.show_today_highlight = true;
        let mut daily = std::collections::HashSet::new();
        for offset in 0..31 {
            let rt = RuntimeState {
                timestamp_secs: ((jan1 + offset) * 86_400 + 43_200) as u64,
                ..RuntimeState::default()
            };
            if let Ok(h) = compute_state_hash(&d, &cfg, &rt) {
                daily.insert(h);
            }
        }
        assert_eq!(daily.len(), 31);
    }

    #[test]
    fn clock_hash_is_stable_within_minute_and_changes_across_minute_boundary() {
        let d = DisplayGeometry::new("DP-1", 1920, 1080);
        let base_cfg = MatConfig::default();
        let rt_a = RuntimeState {
            timestamp_secs: 1_800_000_000,
            ..RuntimeState::default()
        };
        let rt_b = RuntimeState {
            timestamp_secs: 1_800_000_020,
            ..RuntimeState::default()
        };
        let rt_next_min = RuntimeState {
            timestamp_secs: 1_800_000_060,
            ..RuntimeState::default()
        };

        let base_h1 = compute_state_hash(&d, &base_cfg, &rt_a).ok();
        let base_h2 = compute_state_hash(&d, &base_cfg, &rt_next_min).ok();
        assert_eq!(base_h1, base_h2);

        let mut clock_cfg = base_cfg.clone();
        clock_cfg.calendar.show_clock = true;
        let c1 = compute_state_hash(&d, &clock_cfg, &rt_a).ok();
        let c2 = compute_state_hash(&d, &clock_cfg, &rt_b).ok();
        let c3 = compute_state_hash(&d, &clock_cfg, &rt_next_min).ok();
        assert_eq!(c1, c2);
        assert_ne!(c1, c3);
        assert_ne!(c1, base_h1);

        let mut clock_24_cfg = clock_cfg;
        clock_24_cfg.calendar.clock_24h = true;
        let c24 = compute_state_hash(&d, &clock_24_cfg, &rt_a).ok();
        assert_ne!(c1, c24);
    }
}
