//! UniFFI bindings for GridMat Android and iOS apps.
//!
//! All exported functions validate inputs strictly at the FFI boundary and wrap
//! execution in panic-safe guards so faults never unwind across C/JNI/Swift ABI edges.

#![deny(clippy::unwrap_used, clippy::expect_used)]

use std::panic::{catch_unwind, AssertUnwindSafe};

use cuttingmat_core::{
    compute_credit_card_ppi as core_compute_credit_card_ppi, core_version,
    curated_palette_metadata, encode_png, parse_hex_color, render_if_changed,
    swiss_palette_metadata, AlignmentMode, AppMode, CalendarConfig, CalendarStyle,
    CalibrationProfile, CustomPalette, DisplayGeometry, EdidStatus, GridLayout, GridVariant,
    MatConfig, MeasurementSystem, OledShiftConfig, PaletteId, PaperGuide, RenderDecision,
    RenderError, RgbaColor, RulerPlacement, RuntimeState, SafeInsets, ShadowProfile,
    SolarSyncConfig, ThemeMode, VisualMode, WeekendRule, YearProgressMode, MAX_CANVAS_DIM,
    MAX_CONFIG_BYTES, MAX_RGBA_BYTES,
};

uniffi::setup_scaffolding!();

const MAX_MONITOR_ID_BYTES: usize = 256;
const MAX_CORNER_STAMP_INPUT_BYTES: usize = 4_096;
const MAX_PAPER_GUIDES_INPUT: usize = 64;
const STATE_HASH_LEN: usize = 32;

/// Typed errors surfaced across the UniFFI boundary.
#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum FfiError {
    #[error("invalid input: {0}")]
    InvalidInput(String),
    #[error("render failed: {0}")]
    RenderFailed(String),
    #[error("config error: {0}")]
    ConfigError(String),
}

/// OS chrome safe-area insets in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct FfiSafeInsets {
    pub top: u32,
    pub right: u32,
    pub bottom: u32,
    pub left: u32,
}

/// Target display properties supplied by Android or iOS shells.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiDisplayGeometry {
    pub monitor_id: String,
    pub width_px: u32,
    pub height_px: u32,
    pub scale_factor: f32,
    pub edid_width_mm: Option<f64>,
    pub edid_height_mm: Option<f64>,
    pub safe_insets: FfiSafeInsets,
    pub dpi_override: Option<f64>,
    pub is_oled: bool,
}

/// Visual rendering mode controlling directional shadows and dithering.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum FfiVisualMode {
    Flat,
    FullShadow,
}

/// Procedural directional shadow profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum FfiShadowProfile {
    WindowBlinds,
    BotanicalCanopy,
    StudioVignette,
    DiagonalDappled,
}

/// Top-level rendering mode for GridMat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum FfiAppMode {
    CuttingMat,
    SwissCalendar,
    Hybrid,
}

/// Swiss Typographic Calendar layout variant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum FfiCalendarStyle {
    Auto,
    Style1GeometricCrop,
    Style2EditorialRuled,
    PortraitMobile,
    FoldableTablet,
}

/// Configurable weekend pair used for editorial weekend counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum FfiWeekendRule {
    SatSun,
    FriSat,
}

/// Year-completion progress display mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum FfiYearProgressMode {
    MonthlyRange,
    LiveExact,
}

/// Configuration specific to the Swiss Typographic Calendar Engine.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiCalendarConfig {
    pub style: FfiCalendarStyle,
    pub weekend_rule: FfiWeekendRule,
    pub show_today_highlight: bool,
    pub show_date_stream_on_tablet: bool,
    pub progress_mode: FfiYearProgressMode,
    pub tz_offset_minutes: i32,
    pub show_clock: bool,
    pub clock_24h: bool,
}

/// Grid alignment strategy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum FfiAlignmentMode {
    PixelPerfectSymmetric,
    PhysicalOneToOne,
}

/// Primary grid marker visual style.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum FfiGridVariant {
    Lines,
    Crosshairs,
    Dots,
}

/// Measurement system for ticks and 1:1 physical cell size.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum FfiMeasurementSystem {
    Metric,
    Imperial,
}

/// Edge ruler placement mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum FfiRulerPlacement {
    AllFour,
    TopLeft,
    None,
}

/// Optional reference paper or aspect frame guide.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum FfiPaperGuide {
    A4,
    A5,
    A6,
    UsLetter,
    Frame16x9,
    Frame4x3,
}

/// Theme selection mode supporting OS dark/light synchronization.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum FfiThemeMode {
    Light,
    Dark,
    AutoOs,
}

/// Analytical offline solar lighting configuration.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiSolarSyncConfig {
    pub enabled: bool,
    pub latitude_deg: f64,
    pub tz_offset_minutes: i32,
    pub interval_secs: u64,
}

/// OLED burn-in mitigation Lissajous pixel-shift configuration.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiOledShiftConfig {
    pub enabled: bool,
    pub max_shift_px: u32,
    pub interval_secs: u64,
}

/// Complete cutting-mat configuration passed across UniFFI.
///
/// Palette fields accept canonical built-in IDs (`classic_craft_green`,
/// `matte_charcoal`, `warm_studio_cream`, `drafting_slate_blue`,
/// `terracotta_clay`) or a `#RRGGBB` / `#RRGGBBAA` custom surface hex color.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiMatConfig {
    pub visual_mode: FfiVisualMode,
    pub shadow_profile: FfiShadowProfile,
    pub shadow_angle_deg: f32,
    pub shadow_softness: f32,
    pub shadow_opacity: f32,
    pub grain_opacity: f32,
    pub palette_id: String,
    pub light_palette_id: String,
    pub dark_palette_id: String,
    pub theme_mode: FfiThemeMode,
    pub alignment_mode: FfiAlignmentMode,
    pub target_cell_px: u32,
    pub grid_variant: FfiGridVariant,
    pub measurement_system: FfiMeasurementSystem,
    pub ruler_placement: FfiRulerPlacement,
    pub show_micro_ticks: bool,
    pub show_angle_guides: bool,
    pub show_center_crosshair: bool,
    pub paper_guides: Vec<FfiPaperGuide>,
    pub corner_stamp: Option<String>,
    pub user_padding_px: u32,
    pub oled_shift: FfiOledShiftConfig,
    pub solar_sync: FfiSolarSyncConfig,
    pub credit_card_width_px: Option<f64>,
    pub debug_overlay: bool,
    pub dpi_aware_chrome: bool,
    pub app_mode: FfiAppMode,
    pub calendar: FfiCalendarConfig,
}

/// Runtime environmental signals that may alter effective rendering or freeze motion.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiRuntimeState {
    pub os_dark_mode: bool,
    pub timestamp_secs: u64,
    pub reduced_motion: bool,
    pub low_power_mode: bool,
}

/// Classification of how physical scale (`px_per_mm`) was resolved.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum FfiEdidStatus {
    Valid,
    InvalidFallback,
    CalibrationOverride,
    LogicalDpiFallback,
}

/// Computed cutting-mat geometry returned alongside rendered frames.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct FfiGridLayout {
    pub usable_x: u32,
    pub usable_y: u32,
    pub usable_width: u32,
    pub usable_height: u32,
    pub mat_x: u32,
    pub mat_y: u32,
    pub mat_width: u32,
    pub mat_height: u32,
    pub grid_x: u32,
    pub grid_y: u32,
    pub grid_width: u32,
    pub grid_height: u32,
    pub cell_px_x: u32,
    pub cell_px_y: u32,
    pub cols: u32,
    pub rows: u32,
    pub oled_shift_x: i32,
    pub oled_shift_y: i32,
    pub px_per_mm: f64,
    pub edid_status: FfiEdidStatus,
}

/// Short-circuit decision indicator for conditional rendering calls.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum FfiRenderStatus {
    Unchanged,
    Rendered,
}

/// Result returned by [`render_rgba_if_changed`] and [`render_png_if_changed`].
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiRenderResult {
    pub status: FfiRenderStatus,
    pub state_hash: Vec<u8>,
    pub width_px: u32,
    pub height_px: u32,
    pub pixels_or_png: Vec<u8>,
    pub layout: Option<FfiGridLayout>,
    pub render_time_us: u64,
}

/// Result returned by [`validate_and_normalize_config_toml`].
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiValidationResult {
    pub ok: bool,
    pub normalized_toml: String,
    pub error: Option<String>,
}

/// Display metadata describing a built-in curated cutting-mat palette.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiPaletteInfo {
    pub id: String,
    pub name: String,
    pub surface_hex: String,
    pub minor_hex: String,
    pub major_hex: String,
    pub is_dark: bool,
    pub wcag_contrast_ratio: f64,
}

/// Renders raw RGBA8888 pixel bytes only if the effective `blake3` state hash changed.
#[uniffi::export]
pub fn render_rgba_if_changed(
    display: FfiDisplayGeometry,
    config: FfiMatConfig,
    runtime: FfiRuntimeState,
    last_hash: Option<Vec<u8>>,
) -> Result<FfiRenderResult, FfiError> {
    run_panic_safe(|| {
        let core_display = convert_display(&display)?;
        let core_config = convert_config(&config)?;
        let core_runtime = convert_runtime(&runtime);
        let parsed_hash = parse_last_hash(last_hash.as_deref())?;

        match render_if_changed(&core_display, &core_config, &core_runtime, parsed_hash)
            .map_err(map_render_error)?
        {
            RenderDecision::Unchanged { state_hash } => Ok(FfiRenderResult {
                status: FfiRenderStatus::Unchanged,
                state_hash: state_hash.to_vec(),
                width_px: display.width_px,
                height_px: display.height_px,
                pixels_or_png: Vec::new(),
                layout: None,
                render_time_us: 0,
            }),
            RenderDecision::Rendered(out) => Ok(FfiRenderResult {
                status: FfiRenderStatus::Rendered,
                state_hash: out.state_hash.to_vec(),
                width_px: out.width_px,
                height_px: out.height_px,
                pixels_or_png: out.rgba_pixels,
                layout: Some(convert_layout(&out.layout)),
                render_time_us: out.render_time_us,
            }),
        }
    })
}

/// Renders an RGBA8 PNG buffer only if the effective `blake3` state hash changed.
#[uniffi::export]
pub fn render_png_if_changed(
    display: FfiDisplayGeometry,
    config: FfiMatConfig,
    runtime: FfiRuntimeState,
    last_hash: Option<Vec<u8>>,
) -> Result<FfiRenderResult, FfiError> {
    run_panic_safe(|| {
        let core_display = convert_display(&display)?;
        let core_config = convert_config(&config)?;
        let core_runtime = convert_runtime(&runtime);
        let parsed_hash = parse_last_hash(last_hash.as_deref())?;

        match render_if_changed(&core_display, &core_config, &core_runtime, parsed_hash)
            .map_err(map_render_error)?
        {
            RenderDecision::Unchanged { state_hash } => Ok(FfiRenderResult {
                status: FfiRenderStatus::Unchanged,
                state_hash: state_hash.to_vec(),
                width_px: display.width_px,
                height_px: display.height_px,
                pixels_or_png: Vec::new(),
                layout: None,
                render_time_us: 0,
            }),
            RenderDecision::Rendered(out) => {
                let png_bytes = encode_png(&out).map_err(map_render_error)?;
                Ok(FfiRenderResult {
                    status: FfiRenderStatus::Rendered,
                    state_hash: out.state_hash.to_vec(),
                    width_px: out.width_px,
                    height_px: out.height_px,
                    pixels_or_png: png_bytes,
                    layout: Some(convert_layout(&out.layout)),
                    render_time_us: out.render_time_us,
                })
            }
        }
    })
}

/// Validates and normalizes a raw TOML configuration string with strict size and depth bounds.
#[uniffi::export]
pub fn validate_and_normalize_config_toml(raw_toml: String) -> FfiValidationResult {
    match catch_unwind(AssertUnwindSafe(|| {
        if raw_toml.len() > MAX_CONFIG_BYTES {
            return FfiValidationResult {
                ok: false,
                normalized_toml: String::new(),
                error: Some(format!(
                    "configuration payload too large: {} bytes exceeds limit {MAX_CONFIG_BYTES}",
                    raw_toml.len()
                )),
            };
        }
        match MatConfig::from_toml_bytes(raw_toml.as_bytes()) {
            Ok(cfg) => FfiValidationResult {
                ok: true,
                normalized_toml: format_normalized_toml(&cfg),
                error: None,
            },
            Err(err) => FfiValidationResult {
                ok: false,
                normalized_toml: String::new(),
                error: Some(err.to_string()),
            },
        }
    })) {
        Ok(res) => res,
        Err(_) => FfiValidationResult {
            ok: false,
            normalized_toml: String::new(),
            error: Some("internal panic prevented during config validation".to_string()),
        },
    }
}

/// Converts a measured ISO/IEC 7810 ID-1 credit-card width (`85.60 mm`) in pixels to PPI.
#[uniffi::export]
pub fn compute_credit_card_ppi(card_width_px: f64) -> Result<f64, FfiError> {
    run_panic_safe(|| {
        if !card_width_px.is_finite()
            || card_width_px <= 0.0
            || card_width_px > MAX_CANVAS_DIM as f64
        {
            return Err(FfiError::InvalidInput(format!(
                "card_width_px must be finite and within (0, {MAX_CANVAS_DIM}]"
            )));
        }
        core_compute_credit_card_ppi(card_width_px)
            .map_err(|e| FfiError::InvalidInput(e.to_string()))
    })
}

/// Lists metadata for all 5 built-in curated cutting-mat palettes.
#[uniffi::export]
pub fn list_curated_palettes() -> Vec<FfiPaletteInfo> {
    curated_palette_metadata()
        .into_iter()
        .map(|meta| FfiPaletteInfo {
            id: meta.id.to_owned(),
            name: meta.name.to_owned(),
            surface_hex: meta.surface_hex.to_owned(),
            minor_hex: meta.minor_hex.to_owned(),
            major_hex: meta.major_hex.to_owned(),
            is_dark: meta.is_dark,
            wcag_contrast_ratio: meta.wcag_contrast_ratio,
        })
        .collect()
}

/// Lists metadata for the 4 built-in Swiss Typographic Calendar colorways.
#[uniffi::export]
pub fn list_swiss_palettes() -> Vec<FfiPaletteInfo> {
    swiss_palette_metadata()
        .into_iter()
        .map(|meta| FfiPaletteInfo {
            id: meta.id.to_owned(),
            name: meta.name.to_owned(),
            surface_hex: meta.surface_hex.to_owned(),
            minor_hex: meta.minor_hex.to_owned(),
            major_hex: meta.major_hex.to_owned(),
            is_dark: meta.is_dark,
            wcag_contrast_ratio: meta.wcag_contrast_ratio,
        })
        .collect()
}

/// Returns the default mobile cutting-mat configuration matching core defaults.
#[uniffi::export]
pub fn default_mat_config() -> FfiMatConfig {
    let cfg = MatConfig::default();
    FfiMatConfig {
        visual_mode: match cfg.visual_mode {
            VisualMode::Flat => FfiVisualMode::Flat,
            VisualMode::FullShadow => FfiVisualMode::FullShadow,
        },
        shadow_profile: match cfg.shadow_profile {
            ShadowProfile::WindowBlinds => FfiShadowProfile::WindowBlinds,
            ShadowProfile::BotanicalCanopy => FfiShadowProfile::BotanicalCanopy,
            ShadowProfile::StudioVignette => FfiShadowProfile::StudioVignette,
            ShadowProfile::DiagonalDappled => FfiShadowProfile::DiagonalDappled,
        },
        shadow_angle_deg: cfg.shadow_angle_deg,
        shadow_softness: cfg.shadow_softness,
        shadow_opacity: cfg.shadow_opacity,
        grain_opacity: cfg.grain_opacity,
        palette_id: palette_to_id_string(&cfg.palette),
        light_palette_id: palette_to_id_string(&cfg.light_palette),
        dark_palette_id: palette_to_id_string(&cfg.dark_palette),
        theme_mode: match cfg.theme_mode {
            ThemeMode::Light => FfiThemeMode::Light,
            ThemeMode::Dark => FfiThemeMode::Dark,
            ThemeMode::AutoOs => FfiThemeMode::AutoOs,
        },
        alignment_mode: match cfg.alignment_mode {
            AlignmentMode::PixelPerfectSymmetric => FfiAlignmentMode::PixelPerfectSymmetric,
            AlignmentMode::PhysicalOneToOne => FfiAlignmentMode::PhysicalOneToOne,
        },
        target_cell_px: cfg.target_cell_px,
        grid_variant: match cfg.grid_variant {
            GridVariant::Lines => FfiGridVariant::Lines,
            GridVariant::Crosshairs => FfiGridVariant::Crosshairs,
            GridVariant::Dots => FfiGridVariant::Dots,
        },
        measurement_system: match cfg.measurement_system {
            MeasurementSystem::Metric => FfiMeasurementSystem::Metric,
            MeasurementSystem::Imperial => FfiMeasurementSystem::Imperial,
        },
        ruler_placement: match cfg.ruler_placement {
            RulerPlacement::AllFour => FfiRulerPlacement::AllFour,
            RulerPlacement::TopLeft => FfiRulerPlacement::TopLeft,
            RulerPlacement::None => FfiRulerPlacement::None,
        },
        show_micro_ticks: cfg.show_micro_ticks,
        show_angle_guides: cfg.show_angle_guides,
        show_center_crosshair: cfg.show_center_crosshair,
        paper_guides: Vec::new(),
        corner_stamp: cfg.corner_stamp,
        user_padding_px: cfg.user_padding_px,
        oled_shift: FfiOledShiftConfig {
            enabled: cfg.oled_shift.enabled,
            max_shift_px: cfg.oled_shift.max_shift_px,
            interval_secs: cfg.oled_shift.interval_secs,
        },
        solar_sync: FfiSolarSyncConfig {
            enabled: cfg.solar_sync.enabled,
            latitude_deg: cfg.solar_sync.latitude_deg,
            tz_offset_minutes: cfg.solar_sync.tz_offset_minutes,
            interval_secs: cfg.solar_sync.interval_secs,
        },
        credit_card_width_px: cfg.calibration.map(|c| c.credit_card_width_px),
        debug_overlay: cfg.debug_overlay,
        dpi_aware_chrome: cfg.dpi_aware_chrome,
        app_mode: FfiAppMode::CuttingMat,
        calendar: FfiCalendarConfig {
            style: FfiCalendarStyle::Auto,
            weekend_rule: FfiWeekendRule::SatSun,
            show_today_highlight: false,
            show_date_stream_on_tablet: false,
            progress_mode: FfiYearProgressMode::MonthlyRange,
            tz_offset_minutes: 0,
            show_clock: cfg.calendar.show_clock,
            clock_24h: cfg.calendar.clock_24h,
        },
    }
}

/// Returns the underlying `cuttingmat-core` crate version string.
#[uniffi::export]
pub fn ffi_core_version() -> String {
    core_version().to_owned()
}

fn run_panic_safe<T, F>(f: F) -> Result<T, FfiError>
where
    F: FnOnce() -> Result<T, FfiError>,
{
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(res) => res,
        Err(_) => Err(FfiError::RenderFailed(
            "internal panic prevented at FFI boundary".to_string(),
        )),
    }
}

fn parse_last_hash(raw: Option<&[u8]>) -> Result<Option<[u8; STATE_HASH_LEN]>, FfiError> {
    match raw {
        None => Ok(None),
        Some(bytes) => {
            let arr: [u8; STATE_HASH_LEN] = bytes.try_into().map_err(|_| {
                FfiError::InvalidInput(format!(
                    "last_hash must be exactly {STATE_HASH_LEN} bytes (got {})",
                    bytes.len()
                ))
            })?;
            Ok(Some(arr))
        }
    }
}

fn convert_display(display: &FfiDisplayGeometry) -> Result<DisplayGeometry, FfiError> {
    if display.monitor_id.is_empty()
        || display.monitor_id.len() > MAX_MONITOR_ID_BYTES
        || display.monitor_id.chars().any(char::is_control)
    {
        return Err(FfiError::InvalidInput(format!(
            "monitor_id must be 1..={MAX_MONITOR_ID_BYTES} printable bytes"
        )));
    }
    if display.width_px == 0
        || display.height_px == 0
        || display.width_px > MAX_CANVAS_DIM
        || display.height_px > MAX_CANVAS_DIM
    {
        return Err(FfiError::InvalidInput(format!(
            "invalid display dimensions: {}x{} (must be 1..={MAX_CANVAS_DIM})",
            display.width_px, display.height_px
        )));
    }
    let byte_len = (display.width_px as usize)
        .checked_mul(display.height_px as usize)
        .and_then(|p| p.checked_mul(4))
        .ok_or_else(|| FfiError::InvalidInput("display buffer size overflow".to_string()))?;
    if byte_len > MAX_RGBA_BYTES {
        return Err(FfiError::InvalidInput(format!(
            "RGBA buffer too large: {byte_len} bytes exceeds limit {MAX_RGBA_BYTES}"
        )));
    }
    if !display.scale_factor.is_finite() || !(0.25..=8.0).contains(&display.scale_factor) {
        return Err(FfiError::InvalidInput(format!(
            "scale_factor must be finite and within 0.25..=8.0 (got {})",
            display.scale_factor
        )));
    }

    Ok(DisplayGeometry {
        monitor_id: display.monitor_id.clone(),
        width_px: display.width_px,
        height_px: display.height_px,
        scale_factor: display.scale_factor,
        edid_width_mm: display.edid_width_mm,
        edid_height_mm: display.edid_height_mm,
        safe_insets: SafeInsets {
            top: display.safe_insets.top,
            right: display.safe_insets.right,
            bottom: display.safe_insets.bottom,
            left: display.safe_insets.left,
        },
        dpi_override: display.dpi_override,
        is_oled: display.is_oled,
    })
}

fn convert_config(cfg: &FfiMatConfig) -> Result<MatConfig, FfiError> {
    if cfg.paper_guides.len() > MAX_PAPER_GUIDES_INPUT {
        return Err(FfiError::InvalidInput(format!(
            "too many paper_guides: {} exceeds limit {MAX_PAPER_GUIDES_INPUT}",
            cfg.paper_guides.len()
        )));
    }
    if let Some(stamp) = &cfg.corner_stamp {
        if stamp.len() > MAX_CORNER_STAMP_INPUT_BYTES {
            return Err(FfiError::InvalidInput(format!(
                "corner_stamp exceeds {MAX_CORNER_STAMP_INPUT_BYTES} byte limit"
            )));
        }
    }

    let palette = parse_palette_id(&cfg.palette_id, "palette_id")?;
    let light_palette = parse_palette_id(&cfg.light_palette_id, "light_palette_id")?;
    let dark_palette = parse_palette_id(&cfg.dark_palette_id, "dark_palette_id")?;

    let calibration = match cfg.credit_card_width_px {
        None => None,
        Some(width_px) => {
            if !width_px.is_finite() || width_px <= 0.0 || width_px > MAX_CANVAS_DIM as f64 {
                return Err(FfiError::InvalidInput(format!(
                    "credit_card_width_px must be finite and within (0, {MAX_CANVAS_DIM}]"
                )));
            }
            Some(CalibrationProfile {
                credit_card_width_px: width_px,
            })
        }
    };

    let paper_guides = cfg
        .paper_guides
        .iter()
        .copied()
        .map(|g| match g {
            FfiPaperGuide::A4 => PaperGuide::A4,
            FfiPaperGuide::A5 => PaperGuide::A5,
            FfiPaperGuide::A6 => PaperGuide::A6,
            FfiPaperGuide::UsLetter => PaperGuide::UsLetter,
            FfiPaperGuide::Frame16x9 => PaperGuide::Frame16x9,
            FfiPaperGuide::Frame4x3 => PaperGuide::Frame4x3,
        })
        .collect();

    Ok(MatConfig {
        visual_mode: match cfg.visual_mode {
            FfiVisualMode::Flat => VisualMode::Flat,
            FfiVisualMode::FullShadow => VisualMode::FullShadow,
        },
        shadow_profile: match cfg.shadow_profile {
            FfiShadowProfile::WindowBlinds => ShadowProfile::WindowBlinds,
            FfiShadowProfile::BotanicalCanopy => ShadowProfile::BotanicalCanopy,
            FfiShadowProfile::StudioVignette => ShadowProfile::StudioVignette,
            FfiShadowProfile::DiagonalDappled => ShadowProfile::DiagonalDappled,
        },
        shadow_angle_deg: cfg.shadow_angle_deg,
        shadow_softness: cfg.shadow_softness,
        shadow_opacity: cfg.shadow_opacity,
        grain_opacity: cfg.grain_opacity,
        palette,
        light_palette,
        dark_palette,
        theme_mode: match cfg.theme_mode {
            FfiThemeMode::Light => ThemeMode::Light,
            FfiThemeMode::Dark => ThemeMode::Dark,
            FfiThemeMode::AutoOs => ThemeMode::AutoOs,
        },
        alignment_mode: match cfg.alignment_mode {
            FfiAlignmentMode::PixelPerfectSymmetric => AlignmentMode::PixelPerfectSymmetric,
            FfiAlignmentMode::PhysicalOneToOne => AlignmentMode::PhysicalOneToOne,
        },
        target_cell_px: cfg.target_cell_px,
        grid_variant: match cfg.grid_variant {
            FfiGridVariant::Lines => GridVariant::Lines,
            FfiGridVariant::Crosshairs => GridVariant::Crosshairs,
            FfiGridVariant::Dots => GridVariant::Dots,
        },
        measurement_system: match cfg.measurement_system {
            FfiMeasurementSystem::Metric => MeasurementSystem::Metric,
            FfiMeasurementSystem::Imperial => MeasurementSystem::Imperial,
        },
        ruler_placement: match cfg.ruler_placement {
            FfiRulerPlacement::AllFour => RulerPlacement::AllFour,
            FfiRulerPlacement::TopLeft => RulerPlacement::TopLeft,
            FfiRulerPlacement::None => RulerPlacement::None,
        },
        show_micro_ticks: cfg.show_micro_ticks,
        show_angle_guides: cfg.show_angle_guides,
        show_center_crosshair: cfg.show_center_crosshair,
        paper_guides,
        corner_stamp: cfg.corner_stamp.clone(),
        user_padding_px: cfg.user_padding_px,
        oled_shift: OledShiftConfig {
            enabled: cfg.oled_shift.enabled,
            max_shift_px: cfg.oled_shift.max_shift_px,
            interval_secs: cfg.oled_shift.interval_secs,
        },
        solar_sync: SolarSyncConfig {
            enabled: cfg.solar_sync.enabled,
            latitude_deg: cfg.solar_sync.latitude_deg,
            tz_offset_minutes: cfg.solar_sync.tz_offset_minutes,
            interval_secs: cfg.solar_sync.interval_secs,
        },
        calibration,
        debug_overlay: cfg.debug_overlay,
        dpi_aware_chrome: cfg.dpi_aware_chrome,
        app_mode: match cfg.app_mode {
            FfiAppMode::CuttingMat => AppMode::CuttingMat,
            FfiAppMode::SwissCalendar => AppMode::SwissCalendar,
            FfiAppMode::Hybrid => AppMode::Hybrid,
        },
        calendar: CalendarConfig {
            style: match cfg.calendar.style {
                FfiCalendarStyle::Auto => CalendarStyle::Auto,
                FfiCalendarStyle::Style1GeometricCrop => CalendarStyle::Style1GeometricCrop,
                FfiCalendarStyle::Style2EditorialRuled => CalendarStyle::Style2EditorialRuled,
                FfiCalendarStyle::PortraitMobile => CalendarStyle::PortraitMobile,
                FfiCalendarStyle::FoldableTablet => CalendarStyle::FoldableTablet,
            },
            weekend_rule: match cfg.calendar.weekend_rule {
                FfiWeekendRule::SatSun => WeekendRule::SatSun,
                FfiWeekendRule::FriSat => WeekendRule::FriSat,
            },
            show_today_highlight: cfg.calendar.show_today_highlight,
            show_date_stream_on_tablet: cfg.calendar.show_date_stream_on_tablet,
            progress_mode: match cfg.calendar.progress_mode {
                FfiYearProgressMode::MonthlyRange => YearProgressMode::MonthlyRange,
                FfiYearProgressMode::LiveExact => YearProgressMode::LiveExact,
            },
            tz_offset_minutes: cfg.calendar.tz_offset_minutes,
            auto_tz: false,
            date_override: None,
            show_clock: cfg.calendar.show_clock,
            clock_24h: cfg.calendar.clock_24h,
        },
    }
    .clamped())
}

fn convert_runtime(rt: &FfiRuntimeState) -> RuntimeState {
    RuntimeState {
        os_dark_mode: rt.os_dark_mode,
        timestamp_secs: rt.timestamp_secs,
        reduced_motion: rt.reduced_motion,
        low_power_mode: rt.low_power_mode,
    }
}

fn convert_layout(layout: &GridLayout) -> FfiGridLayout {
    FfiGridLayout {
        usable_x: layout.usable_rect.x,
        usable_y: layout.usable_rect.y,
        usable_width: layout.usable_rect.width,
        usable_height: layout.usable_rect.height,
        mat_x: layout.mat_rect.x,
        mat_y: layout.mat_rect.y,
        mat_width: layout.mat_rect.width,
        mat_height: layout.mat_rect.height,
        grid_x: layout.grid_rect.x,
        grid_y: layout.grid_rect.y,
        grid_width: layout.grid_rect.width,
        grid_height: layout.grid_rect.height,
        cell_px_x: layout.cell_px_x,
        cell_px_y: layout.cell_px_y,
        cols: layout.cols,
        rows: layout.rows,
        oled_shift_x: layout.oled_shift_x,
        oled_shift_y: layout.oled_shift_y,
        px_per_mm: layout.px_per_mm,
        edid_status: match layout.edid_status {
            EdidStatus::Valid => FfiEdidStatus::Valid,
            EdidStatus::InvalidFallback => FfiEdidStatus::InvalidFallback,
            EdidStatus::CalibrationOverride => FfiEdidStatus::CalibrationOverride,
            EdidStatus::LogicalDpiFallback => FfiEdidStatus::LogicalDpiFallback,
        },
    }
}

fn parse_palette_id(raw: &str, field_name: &str) -> Result<PaletteId, FfiError> {
    let trimmed = raw.trim();
    match trimmed {
        "classic_craft_green" => Ok(PaletteId::ClassicCraftGreen),
        "matte_charcoal" => Ok(PaletteId::MatteCharcoal),
        "warm_studio_cream" => Ok(PaletteId::WarmStudioCream),
        "drafting_slate_blue" => Ok(PaletteId::DraftingSlateBlue),
        "terracotta_clay" => Ok(PaletteId::TerracottaClay),
        "swiss_vermilion" => Ok(PaletteId::SwissVermilion),
        "swiss_forest_green" => Ok(PaletteId::SwissForestGreen),
        "swiss_obsidian_accent" => Ok(PaletteId::SwissObsidianAccent),
        "swiss_oled_black" => Ok(PaletteId::SwissOledBlack),
        s if s.starts_with('#') => {
            let surface = parse_hex_color(s).map_err(|e| {
                FfiError::InvalidInput(format!("invalid {field_name} hex color: {e}"))
            })?;
            Ok(PaletteId::Custom(build_custom_palette_from_surface(
                surface,
            )))
        }
        _ => Err(FfiError::InvalidInput(format!(
            "unknown {field_name} '{trimmed}'; expected a curated palette ID or #RRGGBB hex color"
        ))),
    }
}

fn palette_to_id_string(palette: &PaletteId) -> String {
    match palette {
        PaletteId::ClassicCraftGreen => "classic_craft_green".to_string(),
        PaletteId::MatteCharcoal => "matte_charcoal".to_string(),
        PaletteId::WarmStudioCream => "warm_studio_cream".to_string(),
        PaletteId::DraftingSlateBlue => "drafting_slate_blue".to_string(),
        PaletteId::TerracottaClay => "terracotta_clay".to_string(),
        PaletteId::SwissVermilion => "swiss_vermilion".to_string(),
        PaletteId::SwissForestGreen => "swiss_forest_green".to_string(),
        PaletteId::SwissObsidianAccent => "swiss_obsidian_accent".to_string(),
        PaletteId::SwissOledBlack => "swiss_oled_black".to_string(),
        PaletteId::Custom(c) => c.surface.clone(),
    }
}

fn build_custom_palette_from_surface(surface: RgbaColor) -> CustomPalette {
    let opaque_surface = RgbaColor::rgb(surface.r, surface.g, surface.b);
    let is_dark = opaque_surface.relative_luminance() < 0.35;
    let mix = |a: u8, b: u8, t: f32| -> u8 {
        ((a as f32) * (1.0 - t) + (b as f32) * t)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    let (minor, major, border, text) = if is_dark {
        (
            RgbaColor::rgb(
                mix(surface.r, 255, 0.22),
                mix(surface.g, 255, 0.22),
                mix(surface.b, 255, 0.22),
            ),
            RgbaColor::rgb(
                mix(surface.r, 255, 0.72),
                mix(surface.g, 255, 0.72),
                mix(surface.b, 255, 0.72),
            ),
            RgbaColor::rgb(
                mix(surface.r, 255, 0.80),
                mix(surface.g, 255, 0.80),
                mix(surface.b, 255, 0.80),
            ),
            RgbaColor::rgb(
                mix(surface.r, 255, 0.85),
                mix(surface.g, 255, 0.85),
                mix(surface.b, 255, 0.85),
            ),
        )
    } else {
        (
            RgbaColor::rgb(
                mix(surface.r, 0, 0.16),
                mix(surface.g, 0, 0.16),
                mix(surface.b, 0, 0.16),
            ),
            RgbaColor::rgb(
                mix(surface.r, 0, 0.42),
                mix(surface.g, 0, 0.42),
                mix(surface.b, 0, 0.42),
            ),
            RgbaColor::rgb(
                mix(surface.r, 0, 0.56),
                mix(surface.g, 0, 0.56),
                mix(surface.b, 0, 0.56),
            ),
            RgbaColor::rgb(
                mix(surface.r, 0, 0.74),
                mix(surface.g, 0, 0.74),
                mix(surface.b, 0, 0.74),
            ),
        )
    };
    let guide_hex = format!("#{:02X}{:02X}{:02X}9E", major.r, major.g, major.b);
    let shadow_tint = RgbaColor::rgb(
        ((surface.r as f32) * 0.35).round() as u8,
        ((surface.g as f32) * 0.35).round() as u8,
        ((surface.b as f32) * 0.35).round() as u8,
    );

    CustomPalette {
        surface: opaque_surface.to_rgb_hex(),
        minor: minor.to_rgb_hex(),
        major: major.to_rgb_hex(),
        border: border.to_rgb_hex(),
        guide: guide_hex,
        text: text.to_rgb_hex(),
        shadow_tint: Some(shadow_tint.to_rgb_hex()),
    }
}

fn map_render_error(err: RenderError) -> FfiError {
    match err {
        RenderError::InvalidDimensions { .. }
        | RenderError::BufferTooLarge { .. }
        | RenderError::InvalidScaleFactor(_)
        | RenderError::InvalidSafeInsets
        | RenderError::InvalidHexColor(_) => FfiError::InvalidInput(err.to_string()),
        RenderError::ConfigTooLarge { .. }
        | RenderError::ConfigNestingTooDeep { .. }
        | RenderError::ConfigParse(_)
        | RenderError::ConfigIo(_) => FfiError::ConfigError(err.to_string()),
        RenderError::EncodeFailed(_) | RenderError::FontLoadFailed(_) => {
            FfiError::RenderFailed(err.to_string())
        }
    }
}

fn format_normalized_toml(cfg: &MatConfig) -> String {
    let mut out = String::with_capacity(512);
    out.push_str(&format!(
        "visual_mode = \"{}\"\n",
        format_visual_mode(cfg.visual_mode)
    ));
    out.push_str(&format!(
        "shadow_profile = \"{}\"\n",
        format_shadow_profile(cfg.shadow_profile)
    ));
    out.push_str(&format!("shadow_angle_deg = {:.4}\n", cfg.shadow_angle_deg));
    out.push_str(&format!("shadow_softness = {:.4}\n", cfg.shadow_softness));
    out.push_str(&format!("shadow_opacity = {:.4}\n", cfg.shadow_opacity));
    out.push_str(&format!("grain_opacity = {:.4}\n", cfg.grain_opacity));
    append_palette_key(&mut out, "palette", &cfg.palette);
    append_palette_key(&mut out, "light_palette", &cfg.light_palette);
    append_palette_key(&mut out, "dark_palette", &cfg.dark_palette);
    out.push_str(&format!(
        "theme_mode = \"{}\"\n",
        format_theme_mode(cfg.theme_mode)
    ));
    out.push_str(&format!(
        "alignment_mode = \"{}\"\n",
        format_alignment_mode(cfg.alignment_mode)
    ));
    out.push_str(&format!("target_cell_px = {}\n", cfg.target_cell_px));
    out.push_str(&format!(
        "grid_variant = \"{}\"\n",
        format_grid_variant(cfg.grid_variant)
    ));
    out.push_str(&format!(
        "measurement_system = \"{}\"\n",
        format_measurement_system(cfg.measurement_system)
    ));
    out.push_str(&format!(
        "ruler_placement = \"{}\"\n",
        format_ruler_placement(cfg.ruler_placement)
    ));
    out.push_str(&format!("show_micro_ticks = {}\n", cfg.show_micro_ticks));
    out.push_str(&format!("show_angle_guides = {}\n", cfg.show_angle_guides));
    out.push_str(&format!(
        "show_center_crosshair = {}\n",
        cfg.show_center_crosshair
    ));
    let guides: Vec<String> = cfg
        .paper_guides
        .iter()
        .map(|g| format!("\"{}\"", format_paper_guide(*g)))
        .collect();
    out.push_str(&format!("paper_guides = [{}]\n", guides.join(", ")));
    if let Some(stamp) = &cfg.corner_stamp {
        out.push_str(&format!("corner_stamp = {}\n", escape_toml_string(stamp)));
    }
    out.push_str(&format!("user_padding_px = {}\n", cfg.user_padding_px));
    out.push_str(&format!("debug_overlay = {}\n", cfg.debug_overlay));
    out.push_str(&format!("dpi_aware_chrome = {}\n", cfg.dpi_aware_chrome));
    out.push_str(&format!(
        "app_mode = \"{}\"\n",
        format_app_mode(cfg.app_mode)
    ));

    out.push_str("\n[calendar]\n");
    out.push_str(&format!(
        "style = \"{}\"\n",
        format_calendar_style(cfg.calendar.style)
    ));
    match cfg.calendar.weekend_rule {
        WeekendRule::SatSun => out.push_str("weekend_rule = \"SatSun\"\n"),
        WeekendRule::FriSat => out.push_str("weekend_rule = \"FriSat\"\n"),
        WeekendRule::Custom(a, b) => {
            out.push_str(&format!("weekend_rule = {{ Custom = [{a}, {b}] }}\n"));
        }
    }
    out.push_str(&format!(
        "show_today_highlight = {}\n",
        cfg.calendar.show_today_highlight
    ));
    out.push_str(&format!(
        "show_date_stream_on_tablet = {}\n",
        cfg.calendar.show_date_stream_on_tablet
    ));
    out.push_str(&format!(
        "progress_mode = \"{}\"\n",
        format_progress_mode(cfg.calendar.progress_mode)
    ));
    out.push_str(&format!(
        "tz_offset_minutes = {}\n",
        cfg.calendar.tz_offset_minutes
    ));
    out.push_str(&format!("auto_tz = {}\n", cfg.calendar.auto_tz));
    out.push_str(&format!("show_clock = {}\n", cfg.calendar.show_clock));
    out.push_str(&format!("clock_24h = {}\n", cfg.calendar.clock_24h));
    if let Some((y, m, d)) = cfg.calendar.date_override {
        out.push_str(&format!("date_override = [{y}, {m}, {d}]\n"));
    }

    out.push_str("\n[oled_shift]\n");
    out.push_str(&format!("enabled = {}\n", cfg.oled_shift.enabled));
    out.push_str(&format!("max_shift_px = {}\n", cfg.oled_shift.max_shift_px));
    out.push_str(&format!(
        "interval_secs = {}\n",
        cfg.oled_shift.interval_secs
    ));

    out.push_str("\n[solar_sync]\n");
    out.push_str(&format!("enabled = {}\n", cfg.solar_sync.enabled));
    out.push_str(&format!(
        "latitude_deg = {:.4}\n",
        cfg.solar_sync.latitude_deg
    ));
    out.push_str(&format!(
        "tz_offset_minutes = {}\n",
        cfg.solar_sync.tz_offset_minutes
    ));
    out.push_str(&format!(
        "interval_secs = {}\n",
        cfg.solar_sync.interval_secs
    ));

    if let Some(cal) = &cfg.calibration {
        out.push_str("\n[calibration]\n");
        out.push_str(&format!(
            "credit_card_width_px = {:.4}\n",
            cal.credit_card_width_px
        ));
    }
    append_custom_palette_table(&mut out, "palette", &cfg.palette);
    append_custom_palette_table(&mut out, "light_palette", &cfg.light_palette);
    append_custom_palette_table(&mut out, "dark_palette", &cfg.dark_palette);
    out
}

fn append_palette_key(out: &mut String, key: &str, palette: &PaletteId) {
    let variant = match palette {
        PaletteId::ClassicCraftGreen => "ClassicCraftGreen",
        PaletteId::MatteCharcoal => "MatteCharcoal",
        PaletteId::WarmStudioCream => "WarmStudioCream",
        PaletteId::DraftingSlateBlue => "DraftingSlateBlue",
        PaletteId::TerracottaClay => "TerracottaClay",
        PaletteId::SwissVermilion => "SwissVermilion",
        PaletteId::SwissForestGreen => "SwissForestGreen",
        PaletteId::SwissObsidianAccent => "SwissObsidianAccent",
        PaletteId::SwissOledBlack => "SwissOledBlack",
        PaletteId::Custom(_) => return,
    };
    out.push_str(&format!("{key} = \"{variant}\"\n"));
}

fn append_custom_palette_table(out: &mut String, key: &str, palette: &PaletteId) {
    if let PaletteId::Custom(c) = palette {
        out.push_str(&format!("\n[{key}.Custom]\n"));
        out.push_str(&format!("surface = {}\n", escape_toml_string(&c.surface)));
        out.push_str(&format!("minor = {}\n", escape_toml_string(&c.minor)));
        out.push_str(&format!("major = {}\n", escape_toml_string(&c.major)));
        out.push_str(&format!("border = {}\n", escape_toml_string(&c.border)));
        out.push_str(&format!("guide = {}\n", escape_toml_string(&c.guide)));
        out.push_str(&format!("text = {}\n", escape_toml_string(&c.text)));
        if let Some(tint) = &c.shadow_tint {
            out.push_str(&format!("shadow_tint = {}\n", escape_toml_string(tint)));
        }
    }
}

fn escape_toml_string(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for ch in value.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => out.push_str(&format!("\\u{:04X}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn format_visual_mode(m: VisualMode) -> &'static str {
    match m {
        VisualMode::Flat => "Flat",
        VisualMode::FullShadow => "FullShadow",
    }
}

fn format_app_mode(m: AppMode) -> &'static str {
    match m {
        AppMode::CuttingMat => "CuttingMat",
        AppMode::SwissCalendar => "SwissCalendar",
        AppMode::Hybrid => "Hybrid",
    }
}

fn format_calendar_style(s: CalendarStyle) -> &'static str {
    match s {
        CalendarStyle::Auto => "Auto",
        CalendarStyle::Style1GeometricCrop => "Style1GeometricCrop",
        CalendarStyle::Style2EditorialRuled => "Style2EditorialRuled",
        CalendarStyle::PortraitMobile => "PortraitMobile",
        CalendarStyle::FoldableTablet => "FoldableTablet",
    }
}

fn format_progress_mode(p: YearProgressMode) -> &'static str {
    match p {
        YearProgressMode::MonthlyRange => "MonthlyRange",
        YearProgressMode::LiveExact => "LiveExact",
    }
}

fn format_shadow_profile(p: ShadowProfile) -> &'static str {
    match p {
        ShadowProfile::WindowBlinds => "WindowBlinds",
        ShadowProfile::BotanicalCanopy => "BotanicalCanopy",
        ShadowProfile::StudioVignette => "StudioVignette",
        ShadowProfile::DiagonalDappled => "DiagonalDappled",
    }
}

fn format_theme_mode(m: ThemeMode) -> &'static str {
    match m {
        ThemeMode::Light => "Light",
        ThemeMode::Dark => "Dark",
        ThemeMode::AutoOs => "AutoOs",
    }
}

fn format_alignment_mode(m: AlignmentMode) -> &'static str {
    match m {
        AlignmentMode::PixelPerfectSymmetric => "PixelPerfectSymmetric",
        AlignmentMode::PhysicalOneToOne => "PhysicalOneToOne",
    }
}

fn format_grid_variant(v: GridVariant) -> &'static str {
    match v {
        GridVariant::Lines => "Lines",
        GridVariant::Crosshairs => "Crosshairs",
        GridVariant::Dots => "Dots",
    }
}

fn format_measurement_system(s: MeasurementSystem) -> &'static str {
    match s {
        MeasurementSystem::Metric => "Metric",
        MeasurementSystem::Imperial => "Imperial",
    }
}

fn format_ruler_placement(r: RulerPlacement) -> &'static str {
    match r {
        RulerPlacement::AllFour => "AllFour",
        RulerPlacement::TopLeft => "TopLeft",
        RulerPlacement::None => "None",
    }
}

fn format_paper_guide(g: PaperGuide) -> &'static str {
    match g {
        PaperGuide::A4 => "A4",
        PaperGuide::A5 => "A5",
        PaperGuide::A6 => "A6",
        PaperGuide::UsLetter => "UsLetter",
        PaperGuide::Frame16x9 => "Frame16x9",
        PaperGuide::Frame4x3 => "Frame4x3",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_display() -> FfiDisplayGeometry {
        FfiDisplayGeometry {
            monitor_id: "android-cover-0".to_string(),
            width_px: 320,
            height_px: 240,
            scale_factor: 2.0,
            edid_width_mm: Some(68.0),
            edid_height_mm: Some(51.0),
            safe_insets: FfiSafeInsets {
                top: 16,
                right: 0,
                bottom: 12,
                left: 0,
            },
            dpi_override: None,
            is_oled: true,
        }
    }

    fn sample_runtime() -> FfiRuntimeState {
        FfiRuntimeState {
            os_dark_mode: true,
            timestamp_secs: 1_700_000_000,
            reduced_motion: false,
            low_power_mode: false,
        }
    }

    #[test]
    fn renders_rgba_and_short_circuits_on_matching_hash() {
        let display = sample_display();
        let cfg = default_mat_config();
        let rt = sample_runtime();

        let first = render_rgba_if_changed(display.clone(), cfg.clone(), rt.clone(), None);
        assert!(first.is_ok());
        let first = match first {
            Ok(v) => v,
            Err(e) => panic!("expected Ok, got {e}"),
        };
        assert_eq!(first.status, FfiRenderStatus::Rendered);
        assert_eq!(first.state_hash.len(), 32);
        assert_eq!(first.width_px, 320);
        assert_eq!(first.height_px, 240);
        assert_eq!(first.pixels_or_png.len(), 320 * 240 * 4);
        assert!(first.layout.is_some());

        let second = render_rgba_if_changed(display, cfg, rt, Some(first.state_hash.clone()));
        assert!(second.is_ok());
        let second = match second {
            Ok(v) => v,
            Err(e) => panic!("expected Ok, got {e}"),
        };
        assert_eq!(second.status, FfiRenderStatus::Unchanged);
        assert_eq!(second.state_hash, first.state_hash);
        assert!(second.pixels_or_png.is_empty());
        assert!(second.layout.is_none());
    }

    #[test]
    fn renders_png_and_accepts_custom_hex_palette() {
        let display = sample_display();
        let mut cfg = default_mat_config();
        cfg.palette_id = "#223344".to_string();
        cfg.visual_mode = FfiVisualMode::FullShadow;
        let rt = sample_runtime();

        let res = render_png_if_changed(display.clone(), cfg.clone(), rt.clone(), None);
        assert!(res.is_ok());
        let res = match res {
            Ok(v) => v,
            Err(e) => panic!("expected Ok, got {e}"),
        };
        assert_eq!(res.status, FfiRenderStatus::Rendered);
        assert!(res.pixels_or_png.starts_with(b"\x89PNG\r\n\x1a\n"));
        assert_eq!(res.state_hash.len(), 32);

        let hit = render_png_if_changed(display, cfg, rt, Some(res.state_hash));
        assert!(matches!(
            hit,
            Ok(r) if r.status == FfiRenderStatus::Unchanged && r.pixels_or_png.is_empty()
        ));
    }

    #[test]
    fn rejects_invalid_hash_palette_and_dimensions() {
        let display = sample_display();
        let cfg = default_mat_config();
        let rt = sample_runtime();

        let bad_hash = render_rgba_if_changed(
            display.clone(),
            cfg.clone(),
            rt.clone(),
            Some(vec![1, 2, 3]),
        );
        assert!(matches!(bad_hash, Err(FfiError::InvalidInput(_))));

        let mut bad_palette = cfg.clone();
        bad_palette.palette_id = "neon_laser_unknown".to_string();
        assert!(matches!(
            render_rgba_if_changed(display.clone(), bad_palette, rt.clone(), None),
            Err(FfiError::InvalidInput(_))
        ));

        let mut bad_hex = cfg.clone();
        bad_hex.palette_id = "#12345".to_string();
        assert!(matches!(
            render_rgba_if_changed(display.clone(), bad_hex, rt.clone(), None),
            Err(FfiError::InvalidInput(_))
        ));

        let mut zero_dim = display.clone();
        zero_dim.width_px = 0;
        assert!(matches!(
            render_rgba_if_changed(zero_dim, cfg.clone(), rt.clone(), None),
            Err(FfiError::InvalidInput(_))
        ));

        let mut huge_dim = display;
        huge_dim.width_px = 16_000;
        huge_dim.height_px = 16_000;
        assert!(matches!(
            render_rgba_if_changed(huge_dim, cfg, rt, None),
            Err(FfiError::InvalidInput(_))
        ));
    }

    #[test]
    fn validates_and_normalizes_toml_safely() {
        let raw = r#"
visual_mode = "FullShadow"
palette = "MatteCharcoal"
target_cell_px = 9999
grain_opacity = 0.5
corner_stamp = "  STUDIO-01  "
[oled_shift]
max_shift_px = 99
"#;
        let res = validate_and_normalize_config_toml(raw.to_string());
        assert!(res.ok, "unexpected error: {:?}", res.error);
        assert!(res.error.is_none());
        assert!(res.normalized_toml.contains("target_cell_px = 512"));
        assert!(res.normalized_toml.contains("grain_opacity = 0.0400"));
        assert!(res.normalized_toml.contains("max_shift_px = 6"));
        // Verify normalized TOML round-trips cleanly back through core parser.
        let reparsed = MatConfig::from_toml_bytes(res.normalized_toml.as_bytes());
        assert!(reparsed.is_ok());

        let corrupt = validate_and_normalize_config_toml("visual_mode = [unclosed".to_string());
        assert!(!corrupt.ok);
        assert!(corrupt.error.is_some());

        let oversized = " ".repeat(MAX_CONFIG_BYTES + 1);
        let too_big = validate_and_normalize_config_toml(oversized);
        assert!(!too_big.ok);
        assert!(too_big.error.is_some_and(|e| e.contains("too large")));
    }

    #[test]
    fn credit_card_ppi_guards_bounds() {
        let ppi = compute_credit_card_ppi(1000.0);
        assert!(ppi.is_ok());
        if let Ok(v) = ppi {
            assert!((v - 296.729).abs() < 0.1);
        }
        assert!(matches!(
            compute_credit_card_ppi(0.0),
            Err(FfiError::InvalidInput(_))
        ));
        assert!(matches!(
            compute_credit_card_ppi(-50.0),
            Err(FfiError::InvalidInput(_))
        ));
        assert!(matches!(
            compute_credit_card_ppi(f64::NAN),
            Err(FfiError::InvalidInput(_))
        ));
        assert!(matches!(
            compute_credit_card_ppi(20_000.0),
            Err(FfiError::InvalidInput(_))
        ));
    }

    #[test]
    fn lists_five_curated_palettes_and_version() {
        let palettes = list_curated_palettes();
        assert_eq!(palettes.len(), 5);
        assert_eq!(palettes[0].id, "classic_craft_green");
        assert_eq!(palettes[2].id, "warm_studio_cream");
        assert!(!palettes[2].is_dark);
        for p in &palettes {
            assert!(p.surface_hex.starts_with('#'));
            assert!(p.wcag_contrast_ratio > 2.5);
        }
        assert!(!ffi_core_version().is_empty());
    }

    #[test]
    fn dpi_aware_chrome_flag_scales_gutter_and_round_trips_toml() {
        let mut display = sample_display();
        display.width_px = 1080;
        display.height_px = 2400;
        display.scale_factor = 3.0;
        let rt = sample_runtime();

        let mut cfg = default_mat_config();
        assert!(!cfg.dpi_aware_chrome);
        cfg.dpi_aware_chrome = true;

        let res = render_rgba_if_changed(display, cfg, rt, None);
        assert!(res.is_ok());
        if let Ok(r) = res {
            assert_eq!(r.status, FfiRenderStatus::Rendered);
            let layout = r.layout;
            assert!(layout.is_some());
            if let Some(l) = layout {
                assert!(
                    l.mat_x - l.usable_x > 28,
                    "expected dpi-scaled gutter > 28 px"
                );
            }
        }

        let norm = validate_and_normalize_config_toml("dpi_aware_chrome = true\n".to_string());
        assert!(norm.ok);
        assert!(norm.normalized_toml.contains("dpi_aware_chrome = true"));
    }

    #[test]
    fn calendar_toml_round_trips_and_lists_four_swiss_palettes() {
        let raw = r#"
app_mode = "SwissCalendar"
palette = "SwissObsidianAccent"

[calendar]
style = "Style2EditorialRuled"
weekend_rule = "FriSat"
show_today_highlight = true
show_date_stream_on_tablet = true
progress_mode = "LiveExact"
tz_offset_minutes = 360
auto_tz = false
show_clock = true
clock_24h = true
date_override = [2027, 2, 14]
"#;
        let res = validate_and_normalize_config_toml(raw.to_string());
        assert!(res.ok, "unexpected error: {:?}", res.error);
        assert!(res.normalized_toml.contains("app_mode = \"SwissCalendar\""));
        assert!(res
            .normalized_toml
            .contains("style = \"Style2EditorialRuled\""));
        assert!(res.normalized_toml.contains("weekend_rule = \"FriSat\""));
        assert!(res.normalized_toml.contains("show_today_highlight = true"));
        assert!(res
            .normalized_toml
            .contains("show_date_stream_on_tablet = true"));
        assert!(res
            .normalized_toml
            .contains("progress_mode = \"LiveExact\""));
        assert!(res.normalized_toml.contains("tz_offset_minutes = 360"));
        assert!(res.normalized_toml.contains("auto_tz = false"));
        assert!(res.normalized_toml.contains("show_clock = true"));
        assert!(res.normalized_toml.contains("clock_24h = true"));
        assert!(res
            .normalized_toml
            .contains("date_override = [2027, 2, 14]"));

        let parsed = match MatConfig::from_toml_bytes(res.normalized_toml.as_bytes()) {
            Ok(v) => v,
            Err(e) => panic!("normalized calendar TOML must round-trip cleanly: {e}"),
        };
        assert_eq!(parsed.app_mode, AppMode::SwissCalendar);
        assert_eq!(parsed.calendar.style, CalendarStyle::Style2EditorialRuled);
        assert_eq!(parsed.calendar.weekend_rule, WeekendRule::FriSat);
        assert!(parsed.calendar.show_today_highlight);
        assert!(parsed.calendar.show_date_stream_on_tablet);
        assert_eq!(parsed.calendar.progress_mode, YearProgressMode::LiveExact);
        assert_eq!(parsed.calendar.tz_offset_minutes, 360);
        assert!(!parsed.calendar.auto_tz);
        assert!(parsed.calendar.show_clock);
        assert!(parsed.calendar.clock_24h);
        assert_eq!(parsed.calendar.date_override, Some((2027, 2, 14)));

        // Custom weekend pair round-trip.
        let custom_raw = "app_mode = \"Hybrid\"\n[calendar]\nweekend_rule = { Custom = [4, 6] }\n";
        let custom_res = validate_and_normalize_config_toml(custom_raw.to_string());
        assert!(custom_res.ok, "unexpected error: {:?}", custom_res.error);
        let custom_parsed = match MatConfig::from_toml_bytes(custom_res.normalized_toml.as_bytes())
        {
            Ok(v) => v,
            Err(e) => panic!("custom weekend rule round-trips: {e}"),
        };
        assert_eq!(
            custom_parsed.calendar.weekend_rule,
            WeekendRule::Custom(4, 6)
        );

        let swiss = list_swiss_palettes();
        assert_eq!(swiss.len(), 4);
        assert_eq!(swiss[0].id, "swiss_vermilion");
        assert_eq!(swiss[1].id, "swiss_forest_green");
        assert_eq!(swiss[2].id, "swiss_obsidian_accent");
        assert_eq!(swiss[3].id, "swiss_oled_black");
    }
}
