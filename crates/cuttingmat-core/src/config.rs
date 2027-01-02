use std::fs::{self, File};
use std::io::{ErrorKind, Read};
use std::path::Path;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::calendar::math::WeekendRule;
use crate::edid::CalibrationProfile;
use crate::palette::{PaletteId, ThemeMode};

/// Maximum permitted canvas width or height in pixels.
pub const MAX_CANVAS_DIM: u32 = 16_384;
/// Maximum permitted raw RGBA buffer size in bytes (512 MiB).
pub const MAX_RGBA_BYTES: usize = 512 * 1024 * 1024;
/// Maximum permitted config or theme file size in bytes (64 KiB).
pub const MAX_CONFIG_BYTES: usize = 65_536;
/// Maximum permitted nesting depth for config documents.
pub const MAX_CONFIG_DEPTH: usize = 16;
/// ISO/IEC 7810 ID-1 credit-card width in millimeters.
pub const ISO_ID1_CARD_WIDTH_MM: f64 = 85.60;
/// ISO/IEC 7810 ID-1 credit-card height in millimeters.
pub const ISO_ID1_CARD_HEIGHT_MM: f64 = 53.98;

const MAX_CORNER_STAMP_CHARS: usize = 64;
const MAX_PAPER_GUIDES: usize = 8;

/// Typed errors emitted by the core engine and config parser.
#[derive(Debug, Error)]
pub enum RenderError {
    #[error("invalid canvas dimensions: {width}x{height} (must be 1..={MAX_CANVAS_DIM})")]
    InvalidDimensions { width: u32, height: u32 },
    #[error("RGBA buffer too large: {bytes} bytes exceeds limit {limit}")]
    BufferTooLarge { bytes: usize, limit: usize },
    #[error("invalid scale factor: {0} (must be finite and within 0.25..=8.0)")]
    InvalidScaleFactor(f32),
    #[error("safe insets exceed or exhaust display bounds")]
    InvalidSafeInsets,
    #[error("invalid hex color string: {0}")]
    InvalidHexColor(String),
    #[error("image encoding failed: {0}")]
    EncodeFailed(String),
    #[error("embedded font failed to load: {0}")]
    FontLoadFailed(String),
    #[error("configuration payload too large: {bytes} bytes exceeds limit {limit}")]
    ConfigTooLarge { bytes: usize, limit: usize },
    #[error("configuration nesting too deep: {depth} exceeds limit {limit}")]
    ConfigNestingTooDeep { depth: usize, limit: usize },
    #[error("configuration parse error: {0}")]
    ConfigParse(String),
    #[error("configuration I/O error: {0}")]
    ConfigIo(String),
}

/// Visual rendering mode controlling whether directional shadows and dithering run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum VisualMode {
    #[default]
    Flat,
    FullShadow,
}

/// Procedural directional shadow profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ShadowProfile {
    #[default]
    WindowBlinds,
    BotanicalCanopy,
    StudioVignette,
    DiagonalDappled,
}

/// Top-level rendering mode for GridMat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum AppMode {
    #[default]
    CuttingMat,
    SwissCalendar,
    Hybrid,
}

/// Swiss Typographic Calendar layout variant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum CalendarStyle {
    /// Automatically selects layout from aspect ratio (desktop defaults to Style 1).
    #[default]
    Auto,
    Style1GeometricCrop,
    Style2EditorialRuled,
    PortraitMobile,
    FoldableTablet,
}

/// Year-completion progress format.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum YearProgressMode {
    /// Editorial range parity (`0-8% of the / year complete`).
    #[default]
    MonthlyRange,
    /// Live exact day progress (`21.4% of 2027 complete`).
    LiveExact,
}

fn default_auto_tz() -> bool {
    true
}

/// Configuration specific to the Swiss Typographic Calendar Engine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CalendarConfig {
    pub style: CalendarStyle,
    pub weekend_rule: WeekendRule,
    pub show_today_highlight: bool,
    pub show_date_stream_on_tablet: bool,
    pub progress_mode: YearProgressMode,
    pub tz_offset_minutes: i32,
    #[serde(default = "default_auto_tz")]
    pub auto_tz: bool,
    pub date_override: Option<(i32, u8, u8)>,
    #[serde(default)]
    pub show_clock: bool,
    #[serde(default)]
    pub clock_24h: bool,
}

impl Default for CalendarConfig {
    fn default() -> Self {
        Self {
            style: CalendarStyle::Auto,
            weekend_rule: WeekendRule::SatSun,
            show_today_highlight: false,
            show_date_stream_on_tablet: false,
            progress_mode: YearProgressMode::MonthlyRange,
            tz_offset_minutes: 0,
            auto_tz: true,
            date_override: None,
            show_clock: false,
            clock_24h: false,
        }
    }
}

impl CalendarConfig {
    /// Returns a validated copy with clamped timezone offset and date override bounds.
    pub fn clamped(&self) -> Self {
        let date_override = self.date_override.map(|(y, m, d)| {
            let clamped = crate::calendar::math::LocalDate::clamped(y, m, d);
            (clamped.year, clamped.month, clamped.day)
        });
        Self {
            style: self.style,
            weekend_rule: self.weekend_rule,
            show_today_highlight: self.show_today_highlight,
            show_date_stream_on_tablet: self.show_date_stream_on_tablet,
            progress_mode: self.progress_mode,
            tz_offset_minutes: self.tz_offset_minutes.clamp(-720, 840),
            auto_tz: self.auto_tz,
            date_override,
            show_clock: self.show_clock,
            clock_24h: self.clock_24h,
        }
    }
}

/// Grid alignment strategy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum AlignmentMode {
    #[default]
    PixelPerfectSymmetric,
    PhysicalOneToOne,
}

/// Primary grid marker visual style.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum GridVariant {
    #[default]
    Lines,
    Crosshairs,
    Dots,
}

/// Measurement system for ticks and 1:1 physical cell size.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum MeasurementSystem {
    #[default]
    Metric,
    Imperial,
}

/// Edge ruler placement mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum RulerPlacement {
    #[default]
    AllFour,
    TopLeft,
    None,
}

/// Optional reference paper or aspect frame guide drawn inside the mat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PaperGuide {
    A4,
    A5,
    A6,
    UsLetter,
    Frame16x9,
    Frame4x3,
}

/// Purely analytical offline solar lighting configuration.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SolarSyncConfig {
    pub enabled: bool,
    pub latitude_deg: f64,
    pub tz_offset_minutes: i32,
    pub interval_secs: u64,
}

impl Default for SolarSyncConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            latitude_deg: 37.77,
            tz_offset_minutes: -480,
            interval_secs: 1800,
        }
    }
}

/// OLED burn-in mitigation Lissajous pixel-shift configuration.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct OledShiftConfig {
    pub enabled: bool,
    pub max_shift_px: u32,
    pub interval_secs: u64,
}

impl Default for OledShiftConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            max_shift_px: 4,
            interval_secs: 1800,
        }
    }
}

/// Runtime environmental signals that may alter effective rendering or freeze motion.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct RuntimeState {
    pub os_dark_mode: bool,
    pub timestamp_secs: u64,
    pub reduced_motion: bool,
    pub low_power_mode: bool,
}

/// Complete serializable cutting-mat configuration.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MatConfig {
    pub visual_mode: VisualMode,
    pub shadow_profile: ShadowProfile,
    pub shadow_angle_deg: f32,
    pub shadow_softness: f32,
    pub shadow_opacity: f32,
    pub grain_opacity: f32,
    pub palette: PaletteId,
    pub light_palette: PaletteId,
    pub dark_palette: PaletteId,
    pub theme_mode: ThemeMode,
    pub alignment_mode: AlignmentMode,
    pub target_cell_px: u32,
    pub grid_variant: GridVariant,
    pub measurement_system: MeasurementSystem,
    pub ruler_placement: RulerPlacement,
    pub show_micro_ticks: bool,
    pub show_angle_guides: bool,
    pub show_center_crosshair: bool,
    pub paper_guides: Vec<PaperGuide>,
    pub corner_stamp: Option<String>,
    pub user_padding_px: u32,
    pub oled_shift: OledShiftConfig,
    pub solar_sync: SolarSyncConfig,
    pub calibration: Option<CalibrationProfile>,
    pub debug_overlay: bool,
    pub dpi_aware_chrome: bool,
    pub app_mode: AppMode,
    pub calendar: CalendarConfig,
}

impl Default for MatConfig {
    fn default() -> Self {
        Self {
            visual_mode: VisualMode::Flat,
            shadow_profile: ShadowProfile::WindowBlinds,
            shadow_angle_deg: 32.0,
            shadow_softness: 0.55,
            shadow_opacity: 0.28,
            grain_opacity: 0.025,
            palette: PaletteId::ClassicCraftGreen,
            light_palette: PaletteId::WarmStudioCream,
            dark_palette: PaletteId::ClassicCraftGreen,
            theme_mode: ThemeMode::Dark,
            alignment_mode: AlignmentMode::PixelPerfectSymmetric,
            target_cell_px: 64,
            grid_variant: GridVariant::Lines,
            measurement_system: MeasurementSystem::Metric,
            ruler_placement: RulerPlacement::AllFour,
            show_micro_ticks: true,
            show_angle_guides: true,
            show_center_crosshair: true,
            paper_guides: Vec::new(),
            corner_stamp: None,
            user_padding_px: 24,
            oled_shift: OledShiftConfig::default(),
            solar_sync: SolarSyncConfig::default(),
            calibration: None,
            debug_overlay: false,
            dpi_aware_chrome: false,
            app_mode: AppMode::CuttingMat,
            calendar: CalendarConfig::default(),
        }
    }
}

impl MatConfig {
    /// Returns a copy with all numeric fields clamped and text fields sanitized.
    pub fn clamped(&self) -> Self {
        let shadow_angle_deg = if self.shadow_angle_deg.is_finite() {
            self.shadow_angle_deg.rem_euclid(360.0)
        } else {
            32.0
        };
        let shadow_softness = if self.shadow_softness.is_finite() {
            self.shadow_softness.clamp(0.0, 1.0)
        } else {
            0.55
        };
        let shadow_opacity = if self.shadow_opacity.is_finite() {
            self.shadow_opacity.clamp(0.0, 1.0)
        } else {
            0.28
        };
        let grain_opacity = if self.grain_opacity.is_finite() {
            self.grain_opacity.clamp(0.0, 0.04)
        } else {
            0.025
        };
        let mut paper_guides = self.paper_guides.clone();
        paper_guides.truncate(MAX_PAPER_GUIDES);

        let corner_stamp = self.corner_stamp.as_deref().and_then(sanitize_corner_stamp);

        let oled_shift = OledShiftConfig {
            enabled: self.oled_shift.enabled,
            max_shift_px: self.oled_shift.max_shift_px.clamp(0, 6),
            interval_secs: self.oled_shift.interval_secs.max(60),
        };

        let solar_sync = SolarSyncConfig {
            enabled: self.solar_sync.enabled,
            latitude_deg: if self.solar_sync.latitude_deg.is_finite() {
                self.solar_sync.latitude_deg.clamp(-66.5, 66.5)
            } else {
                37.77
            },
            tz_offset_minutes: self.solar_sync.tz_offset_minutes.clamp(-720, 840),
            interval_secs: self.solar_sync.interval_secs.max(60),
        };

        let calibration = self.calibration.filter(|c| {
            c.credit_card_width_px.is_finite()
                && c.credit_card_width_px > 0.0
                && c.credit_card_width_px <= MAX_CANVAS_DIM as f64
        });

        Self {
            visual_mode: self.visual_mode,
            shadow_profile: self.shadow_profile,
            shadow_angle_deg,
            shadow_softness,
            shadow_opacity,
            grain_opacity,
            palette: self.palette.clone(),
            light_palette: self.light_palette.clone(),
            dark_palette: self.dark_palette.clone(),
            theme_mode: self.theme_mode,
            alignment_mode: self.alignment_mode,
            target_cell_px: self.target_cell_px.clamp(8, 512),
            grid_variant: self.grid_variant,
            measurement_system: self.measurement_system,
            ruler_placement: self.ruler_placement,
            show_micro_ticks: self.show_micro_ticks,
            show_angle_guides: self.show_angle_guides,
            show_center_crosshair: self.show_center_crosshair,
            paper_guides,
            corner_stamp,
            user_padding_px: self.user_padding_px.clamp(0, 256),
            oled_shift,
            solar_sync,
            calibration,
            debug_overlay: self.debug_overlay,
            dpi_aware_chrome: self.dpi_aware_chrome,
            app_mode: self.app_mode,
            calendar: self.calendar.clamped(),
        }
    }

    /// Resolves the active palette according to `theme_mode` and OS dark state.
    pub fn active_palette(&self, os_dark_mode: bool) -> &PaletteId {
        match self.theme_mode {
            ThemeMode::Dark => &self.palette,
            ThemeMode::Light => &self.light_palette,
            ThemeMode::AutoOs => {
                if os_dark_mode {
                    &self.dark_palette
                } else {
                    &self.light_palette
                }
            }
        }
    }

    /// Parses and validates a TOML configuration payload with size and nesting guards.
    pub fn from_toml_bytes(bytes: &[u8]) -> Result<Self, RenderError> {
        if bytes.len() > MAX_CONFIG_BYTES {
            return Err(RenderError::ConfigTooLarge {
                bytes: bytes.len(),
                limit: MAX_CONFIG_BYTES,
            });
        }
        let text = std::str::from_utf8(bytes)
            .map_err(|e| RenderError::ConfigParse(format!("invalid UTF-8: {e}")))?;
        check_toml_depth(text, MAX_CONFIG_DEPTH)?;
        let parsed: Self = toml::from_str(text)
            .map_err(|e| RenderError::ConfigParse(format!("invalid TOML: {e}")))?;
        Ok(parsed.clamped())
    }

    /// Parses and validates a JSON configuration payload with size and nesting guards.
    pub fn from_json_bytes(bytes: &[u8]) -> Result<Self, RenderError> {
        if bytes.len() > MAX_CONFIG_BYTES {
            return Err(RenderError::ConfigTooLarge {
                bytes: bytes.len(),
                limit: MAX_CONFIG_BYTES,
            });
        }
        let text = std::str::from_utf8(bytes)
            .map_err(|e| RenderError::ConfigParse(format!("invalid UTF-8: {e}")))?;
        check_json_depth(text, MAX_CONFIG_DEPTH)?;
        let parsed: Self = serde_json::from_str(text)
            .map_err(|e| RenderError::ConfigParse(format!("invalid JSON: {e}")))?;
        Ok(parsed.clamped())
    }

    /// Loads a config file, recovering gracefully by renaming corrupt files to `<name>.bak`.
    pub fn load_or_recover_config(path: &Path) -> (Self, Option<String>) {
        let meta = match fs::symlink_metadata(path) {
            Ok(m) => m,
            Err(e) if e.kind() == ErrorKind::NotFound => return (Self::default(), None),
            Err(e) => {
                return (
                    Self::default(),
                    Some(format!("failed to stat config file: {e}; using defaults")),
                );
            }
        };

        if meta.file_type().is_symlink() {
            return (
                Self::default(),
                Some("config path is a symlink and was rejected; using defaults".to_string()),
            );
        }
        if !meta.file_type().is_file() {
            return (
                Self::default(),
                Some("config path is not a regular file; using defaults".to_string()),
            );
        }

        let file_name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("config");

        if meta.len() > MAX_CONFIG_BYTES as u64 {
            let warn = backup_corrupt_file(path, file_name, "config exceeds 64 KiB limit");
            return (Self::default(), Some(warn));
        }

        let file = match File::open(path) {
            Ok(f) => f,
            Err(e) => {
                return (
                    Self::default(),
                    Some(format!("failed to open config file: {e}; using defaults")),
                );
            }
        };

        let mut buf = Vec::with_capacity((meta.len() as usize).min(MAX_CONFIG_BYTES + 1));
        if let Err(e) = file
            .take((MAX_CONFIG_BYTES + 1) as u64)
            .read_to_end(&mut buf)
        {
            return (
                Self::default(),
                Some(format!("failed to read config file: {e}; using defaults")),
            );
        }

        let is_json = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("json"));

        let parsed = if is_json {
            Self::from_json_bytes(&buf)
        } else {
            Self::from_toml_bytes(&buf)
        };

        match parsed {
            Ok(cfg) => (cfg, None),
            Err(err) => {
                let warn = backup_corrupt_file(path, file_name, &err.to_string());
                (Self::default(), Some(warn))
            }
        }
    }

    /// Returns a privacy-safe JSON summary omitting free-form text and exact geo coordinates.
    pub fn redacted_summary(&self) -> serde_json::Value {
        let clamped = self.clamped();
        let palette_kind = match &clamped.palette {
            PaletteId::ClassicCraftGreen => "ClassicCraftGreen",
            PaletteId::MatteCharcoal => "MatteCharcoal",
            PaletteId::WarmStudioCream => "WarmStudioCream",
            PaletteId::DraftingSlateBlue => "DraftingSlateBlue",
            PaletteId::TerracottaClay => "TerracottaClay",
            PaletteId::SwissVermilion => "SwissVermilion",
            PaletteId::SwissForestGreen => "SwissForestGreen",
            PaletteId::SwissObsidianAccent => "SwissObsidianAccent",
            PaletteId::SwissOledBlack => "SwissOledBlack",
            PaletteId::Custom(_) => "Custom",
        };
        serde_json::json!({
            "active_mode": format!("{:?}", clamped.app_mode),
            "calendar_style": format!("{:?}", clamped.calendar.style),
            "weekend_rule": clamped.calendar.weekend_rule.slug(),
            "today_highlight": clamped.calendar.show_today_highlight,
            "show_clock": clamped.calendar.show_clock,
            "clock_24h": clamped.calendar.clock_24h,
            "visual_mode": format!("{:?}", clamped.visual_mode),
            "shadow_profile": format!("{:?}", clamped.shadow_profile),
            "shadow_opacity": clamped.shadow_opacity,
            "grain_opacity": clamped.grain_opacity,
            "palette": palette_kind,
            "theme_mode": format!("{:?}", clamped.theme_mode),
            "alignment_mode": format!("{:?}", clamped.alignment_mode),
            "target_cell_px": clamped.target_cell_px,
            "grid_variant": format!("{:?}", clamped.grid_variant),
            "measurement_system": format!("{:?}", clamped.measurement_system),
            "ruler_placement": format!("{:?}", clamped.ruler_placement),
            "show_micro_ticks": clamped.show_micro_ticks,
            "show_angle_guides": clamped.show_angle_guides,
            "show_center_crosshair": clamped.show_center_crosshair,
            "paper_guide_count": clamped.paper_guides.len(),
            "has_corner_stamp": clamped.corner_stamp.is_some(),
            "corner_stamp_len": clamped.corner_stamp.as_ref().map_or(0, |s| s.chars().count()),
            "user_padding_px": clamped.user_padding_px,
            "oled_shift_enabled": clamped.oled_shift.enabled,
            "oled_max_shift_px": clamped.oled_shift.max_shift_px,
            "solar_sync_enabled": clamped.solar_sync.enabled,
            "solar_interval_secs": clamped.solar_sync.interval_secs,
            "has_calibration": clamped.calibration.is_some(),
            "debug_overlay": clamped.debug_overlay,
        })
    }
}

fn backup_corrupt_file(path: &Path, file_name: &str, reason: &str) -> String {
    let backup_name = format!("{file_name}.bak");
    let backup_path = path.with_file_name(&backup_name);
    if fs::symlink_metadata(&backup_path).is_ok_and(|m| m.file_type().is_symlink()) {
        return format!("{reason}; skipped .bak overwrite on symlink; using defaults");
    }
    match fs::rename(path, &backup_path) {
        Ok(()) => format!("{reason}; backed up {file_name} to {backup_name}; using defaults"),
        Err(e) => format!("{reason}; failed to back up {file_name} ({e}); using defaults"),
    }
}

/// Strips ANSI escape sequences (CSI/OSC), BiDi controls, and control characters, trims, and caps at 64 chars.
pub(crate) fn sanitize_corner_stamp(input: &str) -> Option<String> {
    let mut out = String::with_capacity(input.len().min(MAX_CORNER_STAMP_CHARS * 4));
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            match chars.peek().copied() {
                // Skip CSI sequence: ESC '[' <params> <final byte>
                Some('[') => {
                    let _ = chars.next();
                    for next in chars.by_ref() {
                        if ('@'..='~').contains(&next) {
                            break;
                        }
                    }
                }
                // Skip OSC sequence: ESC ']' ... (BEL or ST ESC '\')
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
    }
    let trimmed = out.trim();
    if trimmed.is_empty() {
        return None;
    }
    let limited: String = trimmed.chars().take(MAX_CORNER_STAMP_CHARS).collect();
    let final_trim = limited.trim();
    if final_trim.is_empty() {
        None
    } else {
        Some(final_trim.to_string())
    }
}

fn check_json_depth(text: &str, max_depth: usize) -> Result<(), RenderError> {
    let mut depth = 0usize;
    let mut in_string = false;
    let mut escape = false;

    for ch in text.chars() {
        if in_string {
            if escape {
                escape = false;
            } else if ch == '\\' {
                escape = true;
            } else if ch == '"' {
                in_string = false;
            }
            continue;
        }
        match ch {
            '"' => in_string = true,
            '{' | '[' => {
                depth = depth.saturating_add(1);
                if depth > max_depth {
                    return Err(RenderError::ConfigNestingTooDeep {
                        depth,
                        limit: max_depth,
                    });
                }
            }
            '}' | ']' => {
                depth = depth.saturating_sub(1);
            }
            _ => {}
        }
    }
    Ok(())
}

fn check_toml_depth(text: &str, max_depth: usize) -> Result<(), RenderError> {
    let mut inline_depth = 0usize;
    let mut table_depth = 0usize;
    let mut line_start = true;
    let mut bytes = text.as_bytes().iter().copied().enumerate().peekable();

    while let Some((idx, b)) = bytes.next() {
        match b {
            b'\n' | b'\r' => {
                line_start = true;
            }
            b' ' | b'\t' => {}
            b'#' => {
                for (_, nb) in bytes.by_ref() {
                    if nb == b'\n' {
                        line_start = true;
                        break;
                    }
                }
            }
            b'"' => {
                line_start = false;
                let is_multi = text.get(idx..idx + 3) == Some("\"\"\"");
                if is_multi {
                    let _ = bytes.next();
                    let _ = bytes.next();
                    let mut escaped = false;
                    let mut run = 0usize;
                    for (_, nb) in bytes.by_ref() {
                        if escaped {
                            escaped = false;
                            run = 0;
                        } else if nb == b'\\' {
                            escaped = true;
                            run = 0;
                        } else if nb == b'"' {
                            run += 1;
                            if run == 3 {
                                break;
                            }
                        } else {
                            run = 0;
                        }
                    }
                } else {
                    let mut escaped = false;
                    for (_, nb) in bytes.by_ref() {
                        if escaped {
                            escaped = false;
                        } else if nb == b'\\' {
                            escaped = true;
                        } else if nb == b'"' {
                            break;
                        }
                    }
                }
            }
            b'\'' => {
                line_start = false;
                let is_multi = text.get(idx..idx + 3) == Some("'''");
                if is_multi {
                    let _ = bytes.next();
                    let _ = bytes.next();
                    let mut run = 0usize;
                    for (_, nb) in bytes.by_ref() {
                        if nb == b'\'' {
                            run += 1;
                            if run == 3 {
                                break;
                            }
                        } else {
                            run = 0;
                        }
                    }
                } else {
                    for (_, nb) in bytes.by_ref() {
                        if nb == b'\'' {
                            break;
                        }
                    }
                }
            }
            b'[' if line_start && inline_depth == 0 => {
                line_start = false;
                let is_array_table = bytes.peek().is_some_and(|(_, nb)| *nb == b'[');
                if is_array_table {
                    let _ = bytes.next();
                }
                let start = if is_array_table { idx + 2 } else { idx + 1 };
                let mut end = start;
                let mut in_quote: Option<u8> = None;
                let mut escaped = false;
                for (j, nb) in bytes.by_ref() {
                    if let Some(q) = in_quote {
                        if q == b'"' && escaped {
                            escaped = false;
                        } else if q == b'"' && nb == b'\\' {
                            escaped = true;
                        } else if nb == q {
                            in_quote = None;
                        }
                        continue;
                    }
                    if nb == b'"' || nb == b'\'' {
                        in_quote = Some(nb);
                        continue;
                    }
                    if nb == b']' {
                        end = j;
                        if is_array_table && bytes.peek().is_some_and(|(_, nb2)| *nb2 == b']') {
                            let _ = bytes.next();
                        }
                        break;
                    }
                    if nb == b'\n' {
                        end = j;
                        line_start = true;
                        break;
                    }
                }
                if let Some(header) = text.get(start..end) {
                    let segs = count_toml_key_segments(header);
                    table_depth = segs;
                    if table_depth > max_depth {
                        return Err(RenderError::ConfigNestingTooDeep {
                            depth: table_depth,
                            limit: max_depth,
                        });
                    }
                }
            }
            b'{' | b'[' => {
                line_start = false;
                inline_depth = inline_depth.saturating_add(1);
                let total = table_depth.saturating_add(inline_depth);
                if total > max_depth {
                    return Err(RenderError::ConfigNestingTooDeep {
                        depth: total,
                        limit: max_depth,
                    });
                }
            }
            b'}' | b']' => {
                line_start = false;
                inline_depth = inline_depth.saturating_sub(1);
            }
            b'.' => {
                // Track dotted keys like `a.b.c.d = 1` outside quotes and comments.
                if line_start {
                    line_start = false;
                }
                if inline_depth == 0 {
                    // Find segment depth up to '=' on this line.
                    let rest = text.get(idx..).unwrap_or("");
                    if let Some(eq_pos) = rest.find(['=', '\n']) {
                        if rest.as_bytes().get(eq_pos) == Some(&b'=') {
                            let dots = rest[..eq_pos].bytes().filter(|c| *c == b'.').count();
                            let total = table_depth.saturating_add(dots + 1);
                            if total > max_depth {
                                return Err(RenderError::ConfigNestingTooDeep {
                                    depth: total,
                                    limit: max_depth,
                                });
                            }
                        }
                    }
                }
            }
            _ => {
                line_start = false;
            }
        }
    }
    Ok(())
}

fn count_toml_key_segments(header: &str) -> usize {
    let mut count = 1usize;
    let mut in_dq = false;
    let mut in_sq = false;
    for ch in header.chars() {
        match ch {
            '"' if !in_sq => in_dq = !in_dq,
            '\'' if !in_dq => in_sq = !in_sq,
            '.' if !in_dq && !in_sq => count += 1,
            _ => {}
        }
    }
    count
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamps_numeric_and_sanitizes_corner_stamp() {
        let cfg = MatConfig {
            shadow_angle_deg: f32::NAN,
            shadow_softness: 9.0,
            shadow_opacity: -2.0,
            grain_opacity: 0.9,
            target_cell_px: 1024,
            user_padding_px: 999,
            paper_guides: vec![PaperGuide::A4; 20],
            corner_stamp: Some("  \x1b[31mMAT-01\x07\n".to_string() + &"X".repeat(90)),
            oled_shift: OledShiftConfig {
                enabled: true,
                max_shift_px: 42,
                interval_secs: 5,
            },
            solar_sync: SolarSyncConfig {
                enabled: true,
                latitude_deg: 89.0,
                tz_offset_minutes: 2000,
                interval_secs: 1,
            },
            ..MatConfig::default()
        };
        let c = cfg.clamped();
        assert_eq!(c.shadow_angle_deg, 32.0);
        assert_eq!(c.shadow_softness, 1.0);
        assert_eq!(c.shadow_opacity, 0.0);
        assert!((c.grain_opacity - 0.04).abs() < 1e-6);
        assert_eq!(c.target_cell_px, 512);
        assert_eq!(c.user_padding_px, 256);
        assert_eq!(c.paper_guides.len(), 8);
        assert_eq!(c.oled_shift.max_shift_px, 6);
        assert_eq!(c.oled_shift.interval_secs, 60);
        assert_eq!(c.solar_sync.latitude_deg, 66.5);
        assert_eq!(c.solar_sync.tz_offset_minutes, 840);
        assert_eq!(c.solar_sync.interval_secs, 60);
        if let Some(stamp) = c.corner_stamp {
            assert!(stamp.starts_with("MAT-01"));
            assert!(!stamp.contains('\x1b'));
            assert!(!stamp.contains('\x07'));
            assert_eq!(stamp.chars().count(), 64);
        } else {
            panic!("expected sanitized corner stamp");
        }
    }

    #[test]
    fn rejects_oversized_and_deeply_nested_configs() {
        let big = vec![b' '; MAX_CONFIG_BYTES + 1];
        assert!(matches!(
            MatConfig::from_toml_bytes(&big),
            Err(RenderError::ConfigTooLarge { .. })
        ));
        assert!(matches!(
            MatConfig::from_json_bytes(&big),
            Err(RenderError::ConfigTooLarge { .. })
        ));

        let deep_json = format!("{}1{}", "[".repeat(17), "]".repeat(17));
        assert!(matches!(
            MatConfig::from_json_bytes(deep_json.as_bytes()),
            Err(RenderError::ConfigNestingTooDeep { .. })
        ));

        let deep_toml_arr = format!("a = {}1{}", "[".repeat(17), "]".repeat(17));
        assert!(matches!(
            MatConfig::from_toml_bytes(deep_toml_arr.as_bytes()),
            Err(RenderError::ConfigNestingTooDeep { .. })
        ));

        let deep_toml_hdr = format!("[{}]\nx = 1\n", vec!["a"; 17].join("."));
        assert!(matches!(
            MatConfig::from_toml_bytes(deep_toml_hdr.as_bytes()),
            Err(RenderError::ConfigNestingTooDeep { .. })
        ));
    }

    #[test]
    fn recovers_corrupt_config_to_bak() {
        let dir = tempfile::tempdir().ok();
        assert!(dir.is_some());
        if let Some(dir) = dir {
            let path = dir.path().join("config.toml");
            assert!(fs::write(&path, b"not = [valid toml").is_ok());
            let (cfg, warn) = MatConfig::load_or_recover_config(&path);
            assert_eq!(cfg, MatConfig::default());
            assert!(warn.is_some());
            assert!(dir.path().join("config.toml.bak").exists());
        }
    }

    #[test]
    fn redacted_summary_omits_raw_stamp_and_coordinates() {
        let cfg = MatConfig {
            corner_stamp: Some("SECRET-USER-DESK".into()),
            solar_sync: SolarSyncConfig {
                enabled: true,
                latitude_deg: 23.8103,
                tz_offset_minutes: 360,
                interval_secs: 900,
            },
            ..MatConfig::default()
        };
        let s = cfg.redacted_summary().to_string();
        assert!(!s.contains("SECRET-USER-DESK"));
        assert!(!s.contains("23.8103"));
    }
}
