use std::f64::consts::{FRAC_PI_3, TAU};

use serde::{Deserialize, Serialize};

use crate::config::{
    AlignmentMode, MatConfig, MeasurementSystem, RenderError, RulerPlacement, RuntimeState,
    MAX_CANVAS_DIM, MAX_RGBA_BYTES,
};
use crate::edid::{evaluate_edid, EdidStatus};

const DEFAULT_RULER_GUTTER_PX: u32 = 28;
const MIN_DIM_FOR_GUTTER_PX: u32 = 160;
const GOLDEN_RATIO_CONJ: f64 = 0.618_033_988_75;
const SILVER_RATIO_CONJ: f64 = 0.414_213_562_37;

/// OS chrome safe-area insets (notches, taskbars, docks, panels) in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct SafeInsets {
    pub top: u32,
    pub right: u32,
    pub bottom: u32,
    pub left: u32,
}

/// Target display properties used for geometry calculation and state hashing.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DisplayGeometry {
    pub monitor_id: String,
    pub width_px: u32,
    pub height_px: u32,
    #[serde(default = "default_scale_factor")]
    pub scale_factor: f32,
    pub edid_width_mm: Option<f64>,
    pub edid_height_mm: Option<f64>,
    #[serde(default)]
    pub safe_insets: SafeInsets,
    pub dpi_override: Option<f64>,
    #[serde(default)]
    pub is_oled: bool,
}

fn default_scale_factor() -> f32 {
    1.0
}

impl DisplayGeometry {
    /// Creates a standard display description with `scale_factor = 1.0`.
    pub fn new(monitor_id: impl Into<String>, width_px: u32, height_px: u32) -> Self {
        Self {
            monitor_id: monitor_id.into(),
            width_px,
            height_px,
            scale_factor: 1.0,
            edid_width_mm: None,
            edid_height_mm: None,
            safe_insets: SafeInsets::default(),
            dpi_override: None,
            is_oled: false,
        }
    }

    /// Returns a privacy-safe 12-character lowercase `blake3` hex prefix of `monitor_id`.
    pub fn anonymized_id(&self) -> String {
        let hex = blake3::hash(self.monitor_id.as_bytes()).to_hex();
        hex.as_str()[..12].to_string()
    }
}

/// Integer pixel rectangle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RectPx {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// Computed cutting-mat geometry derived from display bounds, config, and runtime state.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct GridLayout {
    pub usable_rect: RectPx,
    pub mat_rect: RectPx,
    pub grid_rect: RectPx,
    pub cell_px_x: u32,
    pub cell_px_y: u32,
    pub cell_px_x_f64: f64,
    pub cell_px_y_f64: f64,
    pub cols: u32,
    pub rows: u32,
    pub margin_left: u32,
    pub margin_right: u32,
    pub margin_top: u32,
    pub margin_bottom: u32,
    pub oled_shift_x: i32,
    pub oled_shift_y: i32,
    pub px_per_mm: f64,
    pub edid_status: EdidStatus,
}

/// Snaps a 1px hairline coordinate to the center of an exact integer pixel (`floor(c) + 0.5`).
#[inline]
pub fn snap_hairline(coord: f64) -> f64 {
    coord.floor() + 0.5
}

/// Validates display dimensions, buffer byte limit, and scale factor before allocation.
pub(crate) fn validate_display(display: &DisplayGeometry) -> Result<usize, RenderError> {
    if display.width_px == 0
        || display.height_px == 0
        || display.width_px > MAX_CANVAS_DIM
        || display.height_px > MAX_CANVAS_DIM
    {
        return Err(RenderError::InvalidDimensions {
            width: display.width_px,
            height: display.height_px,
        });
    }
    if !display.scale_factor.is_finite() || !(0.25..=8.0).contains(&display.scale_factor) {
        return Err(RenderError::InvalidScaleFactor(display.scale_factor));
    }
    let pixels = (display.width_px as usize)
        .checked_mul(display.height_px as usize)
        .ok_or(RenderError::BufferTooLarge {
            bytes: usize::MAX,
            limit: MAX_RGBA_BYTES,
        })?;
    let bytes = pixels.checked_mul(4).ok_or(RenderError::BufferTooLarge {
        bytes: usize::MAX,
        limit: MAX_RGBA_BYTES,
    })?;
    if bytes > MAX_RGBA_BYTES {
        return Err(RenderError::BufferTooLarge {
            bytes,
            limit: MAX_RGBA_BYTES,
        });
    }
    Ok(bytes)
}

/// Computes the bounded deterministic Lissajous OLED pixel-shift vector `(dx, dy)`.
pub fn compute_oled_shift(
    max_shift_px: u32,
    epoch_bucket: u64,
    enabled: bool,
    reduced_motion: bool,
    low_power_mode: bool,
    slack_x: u32,
    slack_y: u32,
) -> (i32, i32) {
    if !enabled || reduced_motion || low_power_mode || max_shift_px == 0 {
        return (0, 0);
    }
    let clamped_max = max_shift_px.min(6) as f64;
    let t = (epoch_bucket % 1_000_000_000) as f64;
    let raw_dx = (clamped_max * (t * GOLDEN_RATIO_CONJ * TAU).sin()).round() as i32;
    let raw_dy = (clamped_max * (t * SILVER_RATIO_CONJ * TAU + FRAC_PI_3).sin()).round() as i32;
    let limit_x = max_shift_px.min(6).min(slack_x) as i32;
    let limit_y = max_shift_px.min(6).min(slack_y) as i32;
    (
        raw_dx.clamp(-limit_x, limit_x),
        raw_dy.clamp(-limit_y, limit_y),
    )
}

/// Returns the UI chrome scale factor for ruler gutters, labels, ticks, and guides.
///
/// Always returns `1.0` unless `cfg.dpi_aware_chrome` is enabled so desktop/golden
/// layouts remain bit-identical by default.
#[inline]
pub(crate) fn effective_ui_scale(display: &DisplayGeometry, cfg: &MatConfig) -> f32 {
    if cfg.dpi_aware_chrome {
        display.scale_factor.clamp(1.0, 4.0)
    } else {
        1.0
    }
}

/// Computes safe-area, ruler gutter, symmetric/physical grid geometry, and OLED shift.
pub fn compute_layout(
    display: &DisplayGeometry,
    config: &MatConfig,
    runtime: &RuntimeState,
) -> Result<GridLayout, RenderError> {
    let _ = validate_display(display)?;
    let cfg = config.clamped();
    let ui_scale = effective_ui_scale(display, &cfg);

    let inset_h = display
        .safe_insets
        .left
        .saturating_add(display.safe_insets.right);
    let inset_v = display
        .safe_insets
        .top
        .saturating_add(display.safe_insets.bottom);
    if inset_h >= display.width_px || inset_v >= display.height_px {
        return Err(RenderError::InvalidSafeInsets);
    }

    let raw_avail_w = display.width_px - inset_h;
    let raw_avail_h = display.height_px - inset_v;

    // Preserve at least 1px usable region if user padding exceeds a tiny test canvas.
    let eff_pad_x = cfg.user_padding_px.min(raw_avail_w.saturating_sub(1) / 2);
    let eff_pad_y = cfg.user_padding_px.min(raw_avail_h.saturating_sub(1) / 2);

    let usable_rect = RectPx {
        x: display.safe_insets.left.saturating_add(eff_pad_x),
        y: display.safe_insets.top.saturating_add(eff_pad_y),
        width: raw_avail_w - eff_pad_x * 2,
        height: raw_avail_h - eff_pad_y * 2,
    };

    // Reserve symmetric ruler gutter when edge rulers are enabled and display is large enough.
    let min_dim = (MIN_DIM_FOR_GUTTER_PX as f32 * ui_scale).round() as u32;
    let gutter = if cfg.ruler_placement != RulerPlacement::None
        && usable_rect.width >= min_dim
        && usable_rect.height >= min_dim
    {
        (DEFAULT_RULER_GUTTER_PX as f32 * ui_scale).round() as u32
    } else {
        0
    };

    let mat_rect = RectPx {
        x: usable_rect.x + gutter,
        y: usable_rect.y + gutter,
        width: usable_rect.width.saturating_sub(gutter * 2).max(1),
        height: usable_rect.height.saturating_sub(gutter * 2).max(1),
    };

    let scale = evaluate_edid(display, cfg.calibration);

    let (cols, rows, grid_w, grid_h, cell_px_x, cell_px_y, cell_px_x_f64, cell_px_y_f64) =
        match cfg.alignment_mode {
            AlignmentMode::PixelPerfectSymmetric => {
                let target = cfg.target_cell_px.clamp(8, 512);
                let c = (mat_rect.width / target).max(1);
                let r = (mat_rect.height / target).max(1);
                let gw = (c.saturating_mul(target)).min(mat_rect.width).max(1);
                let gh = (r.saturating_mul(target)).min(mat_rect.height).max(1);
                let cx = if c == 1 { gw } else { target };
                let cy = if r == 1 { gh } else { target };
                (c, r, gw, gh, cx, cy, cx as f64, cy as f64)
            }
            AlignmentMode::PhysicalOneToOne => {
                let major_mm = match cfg.measurement_system {
                    MeasurementSystem::Metric => 10.0,
                    MeasurementSystem::Imperial => 25.4,
                };
                let cell_f64 = (major_mm * scale.px_per_mm).max(8.0);
                let c = ((mat_rect.width as f64 / cell_f64).floor().max(1.0)) as u32;
                let r = ((mat_rect.height as f64 / cell_f64).floor().max(1.0)) as u32;
                let gw = ((c as f64 * cell_f64).round() as u32).clamp(1, mat_rect.width);
                let gh = ((r as f64 * cell_f64).round() as u32).clamp(1, mat_rect.height);
                let cx = (gw / c).max(1);
                let cy = (gh / r).max(1);
                (c, r, gw, gh, cx, cy, cell_f64, cell_f64)
            }
        };

    let rem_x = usable_rect.width.saturating_sub(grid_w);
    let rem_y = usable_rect.height.saturating_sub(grid_h);
    let base_left = rem_x / 2;
    let base_right = rem_x - base_left;
    let base_top = rem_y / 2;
    let base_bottom = rem_y - base_top;

    let epoch_bucket = runtime.timestamp_secs / cfg.oled_shift.interval_secs.max(60);
    let slack_x = base_left.min(base_right).saturating_sub(gutter);
    let slack_y = base_top.min(base_bottom).saturating_sub(gutter);
    let (oled_shift_x, oled_shift_y) = compute_oled_shift(
        cfg.oled_shift.max_shift_px,
        epoch_bucket,
        cfg.oled_shift.enabled,
        runtime.reduced_motion,
        runtime.low_power_mode,
        slack_x,
        slack_y,
    );

    let margin_left = (base_left as i32 + oled_shift_x) as u32;
    let margin_right = rem_x.saturating_sub(margin_left);
    let margin_top = (base_top as i32 + oled_shift_y) as u32;
    let margin_bottom = rem_y.saturating_sub(margin_top);

    let grid_rect = RectPx {
        x: usable_rect.x + margin_left,
        y: usable_rect.y + margin_top,
        width: grid_w,
        height: grid_h,
    };

    Ok(GridLayout {
        usable_rect,
        mat_rect,
        grid_rect,
        cell_px_x,
        cell_px_y,
        cell_px_x_f64,
        cell_px_y_f64,
        cols,
        rows,
        margin_left,
        margin_right,
        margin_top,
        margin_bottom,
        oled_shift_x,
        oled_shift_y,
        px_per_mm: scale.px_per_mm,
        edid_status: scale.status,
    })
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    #[test]
    fn snap_hairline_targets_pixel_centers() {
        assert_eq!(snap_hairline(0.0), 0.5);
        assert_eq!(snap_hairline(10.0), 10.5);
        assert_eq!(snap_hairline(10.2), 10.5);
        assert_eq!(snap_hairline(10.99), 10.5);
        assert_eq!(snap_hairline(-1.2), -1.5);
    }

    #[test]
    fn oled_shift_freezes_and_stays_bounded() {
        assert_eq!(
            compute_oled_shift(6, 5, false, false, false, 10, 10),
            (0, 0)
        );
        assert_eq!(compute_oled_shift(6, 5, true, true, false, 10, 10), (0, 0));
        assert_eq!(compute_oled_shift(6, 5, true, false, true, 10, 10), (0, 0));

        let mut saw_nonzero_x = false;
        let mut saw_nonzero_y = false;
        for bucket in 0..120 {
            let (dx, dy) = compute_oled_shift(12, bucket, true, false, false, 3, 5);
            assert!(dx.abs() <= 3);
            assert!(dy.abs() <= 5);
            if dx != 0 {
                saw_nonzero_x = true;
            }
            if dy != 0 {
                saw_nonzero_y = true;
            }
        }
        assert!(saw_nonzero_x && saw_nonzero_y);
    }

    #[test]
    fn rejects_invalid_display_bounds_and_insets() {
        let cfg = MatConfig::default();
        let rt = RuntimeState::default();

        assert!(matches!(
            compute_layout(&DisplayGeometry::new("m", 0, 1080), &cfg, &rt),
            Err(RenderError::InvalidDimensions { .. })
        ));
        assert!(matches!(
            compute_layout(&DisplayGeometry::new("m", 16_385, 1080), &cfg, &rt),
            Err(RenderError::InvalidDimensions { .. })
        ));
        assert!(matches!(
            compute_layout(&DisplayGeometry::new("m", 16_000, 16_000), &cfg, &rt),
            Err(RenderError::BufferTooLarge { .. })
        ));
        let mut bad_sf = DisplayGeometry::new("m", 1920, 1080);
        bad_sf.scale_factor = 0.0;
        assert!(matches!(
            compute_layout(&bad_sf, &cfg, &rt),
            Err(RenderError::InvalidScaleFactor(_))
        ));
        let mut bad_insets = DisplayGeometry::new("m", 100, 100);
        bad_insets.safe_insets = SafeInsets {
            top: 60,
            bottom: 40,
            left: 0,
            right: 0,
        };
        assert!(matches!(
            compute_layout(&bad_insets, &cfg, &rt),
            Err(RenderError::InvalidSafeInsets)
        ));
    }

    proptest! {
        #[test]
        fn symmetric_margins_within_one_pixel(
            w in 64u32..4096,
            h in 64u32..2560,
            top in 0u32..20,
            right in 0u32..20,
            bottom in 0u32..20,
            left in 0u32..20,
            cell in 8u32..512,
            pad in 0u32..64,
            ruler_idx in 0u8..3,
        ) {
            let mut d = DisplayGeometry::new("test-mon", w, h);
            d.safe_insets = SafeInsets { top, right, bottom, left };
            let ruler = match ruler_idx {
                0 => RulerPlacement::AllFour,
                1 => RulerPlacement::TopLeft,
                _ => RulerPlacement::None,
            };
            let mut cfg = MatConfig {
                alignment_mode: AlignmentMode::PixelPerfectSymmetric,
                target_cell_px: cell,
                user_padding_px: pad,
                ruler_placement: ruler,
                ..MatConfig::default()
            };
            cfg.oled_shift.enabled = false;
            let rt = RuntimeState::default();
            let layout = compute_layout(&d, &cfg, &rt);
            prop_assert!(layout.is_ok());
            if let Ok(layout) = layout {
                prop_assert!(layout.grid_rect.x >= layout.usable_rect.x);
                prop_assert!(layout.grid_rect.y >= layout.usable_rect.y);
                prop_assert!(layout.grid_rect.x + layout.grid_rect.width <= layout.usable_rect.x + layout.usable_rect.width);
                prop_assert!(layout.grid_rect.y + layout.grid_rect.height <= layout.usable_rect.y + layout.usable_rect.height);
                prop_assert!((layout.margin_left as i64 - layout.margin_right as i64).abs() <= 1);
                prop_assert!((layout.margin_top as i64 - layout.margin_bottom as i64).abs() <= 1);
            }
        }
    }
}
