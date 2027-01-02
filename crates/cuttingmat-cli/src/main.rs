#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]

//! Headless GridMat CLI (`gridmat`): renderer, benchmark runner, palette listing,
//! and PII-redacted diagnostics exporter.

use std::collections::VecDeque;
use std::fs::{self, File};
use std::hint::black_box;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

use clap::{Args, Parser, Subcommand, ValueEnum};
use cuttingmat_core::{
    composite_glass_hud_centered, compute_layout, compute_month_summary, curated_palette_metadata,
    encode_bmp, encode_png, evaluate_edid, next_local_midnight_utc_secs, render, render_if_changed,
    resolve_effective_date, state_hash_hex, swiss_palette_metadata, AlignmentMode, AppMode,
    CalendarStyle, CustomPalette, DisplayGeometry, EdidStatus, GlassHudInfo, GridVariant,
    LocalDate, MatConfig, MeasurementSystem, PaletteId, PaperGuide, RenderDecision, RulerPlacement,
    RuntimeState, SafeInsets, ShadowProfile, VisualMode, WeekendRule, YearProgressMode,
    MAX_CONFIG_BYTES,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tempfile::Builder;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

const MAX_DIAG_EVENTS: usize = 50;
const MAX_EVENTS_LOG_BYTES: u64 = 2 * 1024 * 1024;
const CACHE_HIT_ITERS_PER_SAMPLE: u32 = 200;

#[derive(Debug, Parser)]
#[command(
    name = "gridmat",
    version,
    about = "Offline-first procedural cutting mat wallpaper CLI"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Render a single wallpaper image (PNG or BMP) atomically.
    Render(Box<RenderArgs>),
    /// Export a sanitized JSON or ZIP diagnostics bundle.
    Diag(DiagArgs),
    /// Benchmark core rendering latency and optionally assert CI budgets.
    Bench(BenchArgs),
    /// List curated built-in matte craft palettes.
    Palettes(PalettesArgs),
    /// Dump perpetual calendar month metadata as JSON for automated verification.
    CalendarDump(CalendarDumpArgs),
}

#[derive(Debug, Args)]
struct CalendarDumpArgs {
    #[arg(long, default_value_t = 2020)]
    from_year: i32,
    #[arg(long, default_value_t = 2040)]
    to_year: i32,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum AppModeArg {
    CuttingMat,
    SwissCalendar,
    Hybrid,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum CalendarStyleArg {
    Auto,
    Style1,
    Style2,
    Portrait,
    Foldable,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum WeekendRuleArg {
    SatSun,
    FriSat,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum ProgressModeArg {
    Range,
    Exact,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum ModeArg {
    Flat,
    Shadow,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum ShadowProfileArg {
    Blinds,
    Canopy,
    Vignette,
    DiagonalDappled,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum PaletteArg {
    Green,
    Charcoal,
    Cream,
    Slate,
    Terracotta,
    SwissVermilion,
    SwissForest,
    SwissObsidian,
    SwissOled,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum RulersArg {
    All,
    TopLeft,
    None,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum VariantArg {
    Lines,
    Crosshairs,
    Dots,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum PaperGuideArg {
    #[value(name = "a4")]
    A4,
    #[value(name = "a5")]
    A5,
    #[value(name = "a6")]
    A6,
    #[value(name = "us-letter")]
    UsLetter,
    #[value(name = "16x9", alias = "frame-16x9")]
    Frame16x9,
    #[value(name = "4x3", alias = "frame-4x3")]
    Frame4x3,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum ImageFormatArg {
    Png,
    Bmp,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum DiagFormatArg {
    Json,
    Zip,
}

#[derive(Debug, Args)]
struct RenderArgs {
    #[arg(long, default_value_t = 1920)]
    width: u32,
    #[arg(long, default_value_t = 1080)]
    height: u32,
    #[arg(long, default_value_t = 1.0)]
    scale: f32,
    #[arg(long, default_value = "cli-display")]
    monitor_id: String,
    #[arg(long, allow_hyphen_values = true)]
    edid_width_mm: Option<f64>,
    #[arg(long, allow_hyphen_values = true)]
    edid_height_mm: Option<f64>,
    #[arg(long, default_value_t = 0)]
    safe_top: u32,
    #[arg(long, default_value_t = 0)]
    safe_right: u32,
    #[arg(long, default_value_t = 0)]
    safe_bottom: u32,
    #[arg(long, default_value_t = 0)]
    safe_left: u32,
    #[arg(long)]
    padding: Option<u32>,
    #[arg(long, value_enum)]
    mode: Option<ModeArg>,
    #[arg(long, value_enum)]
    shadow_profile: Option<ShadowProfileArg>,
    #[arg(long)]
    shadow_opacity: Option<f32>,
    #[arg(long)]
    grain_opacity: Option<f32>,
    #[arg(long, value_enum)]
    palette: Option<PaletteArg>,
    #[arg(long)]
    custom_surface: Option<String>,
    #[arg(long)]
    custom_minor: Option<String>,
    #[arg(long)]
    custom_major: Option<String>,
    #[arg(long)]
    custom_border: Option<String>,
    #[arg(long)]
    custom_guide: Option<String>,
    #[arg(long)]
    custom_text: Option<String>,
    #[arg(long)]
    custom_shadow_tint: Option<String>,
    #[arg(long)]
    cell_px: Option<u32>,
    #[arg(long, default_missing_value = "true", num_args = 0..=1)]
    physical_1to1: Option<bool>,
    #[arg(long, conflicts_with = "imperial")]
    metric: bool,
    #[arg(long, conflicts_with = "metric")]
    imperial: bool,
    #[arg(long, value_enum)]
    rulers: Option<RulersArg>,
    #[arg(long, value_enum)]
    variant: Option<VariantArg>,
    #[arg(long, default_missing_value = "true", num_args = 0..=1)]
    angle_guides: Option<bool>,
    #[arg(long = "paper-guide", value_enum)]
    paper_guides: Vec<PaperGuideArg>,
    #[arg(long)]
    stamp: Option<String>,
    #[arg(long, default_missing_value = "true", num_args = 0..=1)]
    oled_shift: Option<bool>,
    #[arg(long, default_missing_value = "true", num_args = 0..=1)]
    solar_sync: Option<bool>,
    #[arg(long, default_missing_value = "true", num_args = 0..=1)]
    debug_overlay: Option<bool>,
    #[arg(long, value_enum)]
    app_mode: Option<AppModeArg>,
    #[arg(long, value_enum)]
    calendar_style: Option<CalendarStyleArg>,
    #[arg(long, value_enum)]
    weekend_rule: Option<WeekendRuleArg>,
    #[arg(long, default_missing_value = "true", num_args = 0..=1)]
    today_highlight: Option<bool>,
    #[arg(long, value_enum)]
    progress_mode: Option<ProgressModeArg>,
    #[arg(long, allow_hyphen_values = true)]
    tz_offset_minutes: Option<i32>,
    #[arg(long)]
    date: Option<String>,
    #[arg(long, default_missing_value = "true", num_args = 0..=1)]
    clock: Option<bool>,
    #[arg(long, default_missing_value = "true", num_args = 0..=1)]
    clock_24h: Option<bool>,
    #[arg(long)]
    hud_preview: bool,
    #[arg(long)]
    config: Option<PathBuf>,
    #[arg(long, value_enum)]
    format: Option<ImageFormatArg>,
    #[arg(long)]
    output: PathBuf,
}

#[derive(Debug, Args)]
struct DiagArgs {
    #[arg(long)]
    export: PathBuf,
    #[arg(long)]
    config: Option<PathBuf>,
    #[arg(long, value_enum)]
    format: Option<DiagFormatArg>,
    #[arg(long)]
    events_log: Option<PathBuf>,
    #[arg(long, default_value = "primary-display")]
    monitor_id: String,
    #[arg(long, default_value_t = 1920)]
    width: u32,
    #[arg(long, default_value_t = 1080)]
    height: u32,
    #[arg(long, default_value_t = 1.0)]
    scale: f32,
    #[arg(long, allow_hyphen_values = true)]
    edid_width_mm: Option<f64>,
    #[arg(long, allow_hyphen_values = true)]
    edid_height_mm: Option<f64>,
    #[arg(long, default_value_t = 0)]
    safe_top: u32,
    #[arg(long, default_value_t = 0)]
    safe_right: u32,
    #[arg(long, default_value_t = 0)]
    safe_bottom: u32,
    #[arg(long, default_value_t = 0)]
    safe_left: u32,
}

#[derive(Debug, Args)]
struct BenchArgs {
    #[arg(long)]
    assert_budgets: bool,
    #[arg(long)]
    json: bool,
    #[arg(long, default_value_t = 5)]
    iterations: usize,
}

#[derive(Debug, Args)]
struct PalettesArgs {
    #[arg(long)]
    json: bool,
}

/// Redacts `$HOME`, `$USERPROFILE`, and OS usernames from diagnostic strings and JSON values.
#[derive(Debug, Clone)]
struct Redactor {
    home_needles: Vec<String>,
    user_needles: Vec<String>,
}

impl Redactor {
    fn from_env() -> Self {
        let mut homes = Vec::new();
        for key in ["HOME", "USERPROFILE"] {
            if let Ok(val) = std::env::var(key) {
                homes.push(val);
            }
        }
        let mut users = Vec::new();
        for key in ["USER", "USERNAME", "LOGNAME"] {
            if let Ok(val) = std::env::var(key) {
                users.push(val);
            }
        }
        Self::new(homes, users)
    }

    fn new(raw_homes: Vec<String>, raw_users: Vec<String>) -> Self {
        let mut home_needles = Vec::new();
        for h in raw_homes {
            let trimmed = h.trim().trim_end_matches(['/', '\\']);
            if trimmed.len() >= 2 {
                if !home_needles.contains(&trimmed.to_string()) {
                    home_needles.push(trimmed.to_string());
                }
                let swapped = if trimmed.contains('\\') {
                    trimmed.replace('\\', "/")
                } else {
                    trimmed.replace('/', "\\")
                };
                if swapped != trimmed && !home_needles.contains(&swapped) {
                    home_needles.push(swapped);
                }
            }
        }
        home_needles.sort_by_key(|s| std::cmp::Reverse(s.len()));

        let mut user_needles = Vec::new();
        for u in raw_users {
            let trimmed = u.trim();
            if trimmed.len() >= 2 && !user_needles.contains(&trimmed.to_string()) {
                user_needles.push(trimmed.to_string());
            }
        }
        user_needles.sort_by_key(|s| std::cmp::Reverse(s.len()));

        Self {
            home_needles,
            user_needles,
        }
    }

    fn redact_str(&self, input: &str) -> String {
        let mut out = input.to_string();
        for home in &self.home_needles {
            out = out.replace(home, "<HOME>");
        }
        for user in &self.user_needles {
            if user.len() >= 3 {
                out = out.replace(user, "<USER>");
            } else {
                out = replace_on_word_boundary(&out, user, "<USER>");
            }
        }
        out
    }

    fn redact_json(&self, value: &mut Value) {
        match value {
            Value::String(s) => {
                *s = self.redact_str(s);
            }
            Value::Array(items) => {
                for item in items {
                    self.redact_json(item);
                }
            }
            Value::Object(map) => {
                let old_map = std::mem::take(map);
                for (k, mut v) in old_map {
                    let clean_key = self.redact_str(&k);
                    self.redact_json(&mut v);
                    map.insert(clean_key, v);
                }
            }
            Value::Null | Value::Bool(_) | Value::Number(_) => {}
        }
    }
}

fn replace_on_word_boundary(haystack: &str, needle: &str, replacement: &str) -> String {
    if needle.is_empty() {
        return haystack.to_string();
    }
    let mut out = String::with_capacity(haystack.len());
    let mut search_from = 0usize;
    while let Some(rel) = haystack[search_from..].find(needle) {
        let start = search_from + rel;
        let end = start + needle.len();
        let prev_ok = haystack[..start]
            .chars()
            .next_back()
            .map_or(true, |c| !c.is_ascii_alphanumeric());
        let next_ok = haystack[end..]
            .chars()
            .next()
            .map_or(true, |c| !c.is_ascii_alphanumeric());
        out.push_str(&haystack[search_from..start]);
        if prev_ok && next_ok {
            out.push_str(replacement);
        } else {
            out.push_str(needle);
        }
        search_from = end;
    }
    out.push_str(&haystack[search_from..]);
    out
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct BenchCaseResult {
    name: String,
    width_px: u32,
    height_px: u32,
    mode: String,
    iterations: usize,
    min_ms: f64,
    median_ms: f64,
    p95_ms: f64,
    budget_ms: Option<f64>,
    passed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct BenchReport {
    gridmat_version: String,
    all_passed: bool,
    cases: Vec<BenchCaseResult>,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let result = match cli.command {
        Commands::Render(args) => cmd_render(*args),
        Commands::Diag(args) => cmd_diag(args),
        Commands::Bench(args) => cmd_bench(args),
        Commands::Palettes(args) => cmd_palettes(args),
        Commands::CalendarDump(args) => cmd_calendar_dump(args),
    };
    match result {
        Ok(code) => code,
        Err(err) => {
            let _ = writeln!(io::stderr(), "error: {err}");
            ExitCode::FAILURE
        }
    }
}

fn read_bounded_file(path: &Path, max_bytes: u64, label: &str) -> Result<Vec<u8>, String> {
    let meta = fs::symlink_metadata(path)
        .map_err(|e| format!("failed to inspect {label} '{}': {e}", path.display()))?;
    if meta.file_type().is_symlink() {
        return Err(format!(
            "refusing to read symlink {label} '{}'",
            path.display()
        ));
    }
    if !meta.file_type().is_file() {
        return Err(format!(
            "{label} '{}' is not a regular file",
            path.display()
        ));
    }
    let file = File::open(path)
        .map_err(|e| format!("failed to open {label} '{}': {e}", path.display()))?;
    let mut buf = Vec::new();
    let limit = max_bytes.saturating_add(1);
    file.take(limit)
        .read_to_end(&mut buf)
        .map_err(|e| format!("failed to read {label} '{}': {e}", path.display()))?;
    if (buf.len() as u64) > max_bytes {
        return Err(format!(
            "{label} '{}' exceeds maximum allowed size of {max_bytes} bytes",
            path.display()
        ));
    }
    Ok(buf)
}

fn ensure_not_symlink_or_dir(path: &Path) -> Result<(), String> {
    match fs::symlink_metadata(path) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                return Err(format!(
                    "refusing to write to symlink target '{}'",
                    path.display()
                ));
            }
            if meta.file_type().is_dir() {
                return Err(format!(
                    "refusing to overwrite directory '{}'",
                    path.display()
                ));
            }
            Ok(())
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!(
            "failed to inspect output path '{}': {e}",
            path.display()
        )),
    }
}

fn atomic_write_bytes(path: &Path, bytes: &[u8]) -> Result<(), String> {
    ensure_not_symlink_or_dir(path)?;
    let parent = match path.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    };
    if !parent.exists() {
        return Err(format!(
            "output parent directory '{}' does not exist",
            parent.display()
        ));
    }
    let parent_meta = fs::symlink_metadata(parent)
        .map_err(|e| format!("failed to inspect parent dir '{}': {e}", parent.display()))?;
    if !parent_meta.is_dir() {
        return Err(format!(
            "output parent path '{}' is not a directory",
            parent.display()
        ));
    }

    let mut tmp = Builder::new()
        .prefix(".gridmat-")
        .suffix(".tmp")
        .tempfile_in(parent)
        .map_err(|e| format!("failed to create temp file in '{}': {e}", parent.display()))?;
    tmp.write_all(bytes)
        .map_err(|e| format!("failed to write temp output: {e}"))?;
    tmp.flush()
        .map_err(|e| format!("failed to flush temp output: {e}"))?;
    tmp.as_file()
        .sync_all()
        .map_err(|e| format!("failed to sync temp output: {e}"))?;

    // Re-check immediately before atomic rename to mitigate symlink race.
    ensure_not_symlink_or_dir(path)?;
    tmp.persist(path).map_err(|e| {
        format!(
            "failed to atomically persist '{}' : {}",
            path.display(),
            e.error
        )
    })?;
    Ok(())
}

fn load_config_strict(path: &Path) -> Result<MatConfig, String> {
    let bytes = read_bounded_file(path, MAX_CONFIG_BYTES as u64, "config")?;
    let is_json = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("json"));
    if is_json {
        MatConfig::from_json_bytes(&bytes).map_err(|e| format!("invalid JSON config: {e}"))
    } else {
        MatConfig::from_toml_bytes(&bytes).map_err(|e| format!("invalid TOML config: {e}"))
    }
}

fn infer_image_format(path: &Path, explicit: Option<ImageFormatArg>) -> ImageFormatArg {
    if let Some(fmt) = explicit {
        return fmt;
    }
    match path.extension().and_then(|e| e.to_str()) {
        Some(ext) if ext.eq_ignore_ascii_case("bmp") => ImageFormatArg::Bmp,
        _ => ImageFormatArg::Png,
    }
}

fn infer_diag_format(path: &Path, explicit: Option<DiagFormatArg>) -> DiagFormatArg {
    if let Some(fmt) = explicit {
        return fmt;
    }
    match path.extension().and_then(|e| e.to_str()) {
        Some(ext) if ext.eq_ignore_ascii_case("zip") => DiagFormatArg::Zip,
        _ => DiagFormatArg::Json,
    }
}

fn build_config_from_render_args(args: &RenderArgs) -> Result<MatConfig, String> {
    let mut cfg = match &args.config {
        Some(path) => load_config_strict(path)?,
        None => MatConfig::default(),
    };

    if let Some(pad) = args.padding {
        cfg.user_padding_px = pad;
    }
    if let Some(mode) = args.mode {
        cfg.visual_mode = match mode {
            ModeArg::Flat => VisualMode::Flat,
            ModeArg::Shadow => VisualMode::FullShadow,
        };
    }
    if let Some(profile) = args.shadow_profile {
        cfg.shadow_profile = match profile {
            ShadowProfileArg::Blinds => ShadowProfile::WindowBlinds,
            ShadowProfileArg::Canopy => ShadowProfile::BotanicalCanopy,
            ShadowProfileArg::Vignette => ShadowProfile::StudioVignette,
            ShadowProfileArg::DiagonalDappled => ShadowProfile::DiagonalDappled,
        };
    }
    if let Some(op) = args.shadow_opacity {
        cfg.shadow_opacity = op;
    }
    if let Some(g) = args.grain_opacity {
        cfg.grain_opacity = g;
    }
    if let Some(palette) = args.palette {
        cfg.palette = match palette {
            PaletteArg::Green => PaletteId::ClassicCraftGreen,
            PaletteArg::Charcoal => PaletteId::MatteCharcoal,
            PaletteArg::Cream => PaletteId::WarmStudioCream,
            PaletteArg::Slate => PaletteId::DraftingSlateBlue,
            PaletteArg::Terracotta => PaletteId::TerracottaClay,
            PaletteArg::SwissVermilion => PaletteId::SwissVermilion,
            PaletteArg::SwissForest => PaletteId::SwissForestGreen,
            PaletteArg::SwissObsidian => PaletteId::SwissObsidianAccent,
            PaletteArg::SwissOled => PaletteId::SwissOledBlack,
        };
    }

    let has_custom = args.custom_surface.is_some()
        || args.custom_minor.is_some()
        || args.custom_major.is_some()
        || args.custom_border.is_some()
        || args.custom_guide.is_some()
        || args.custom_text.is_some()
        || args.custom_shadow_tint.is_some();
    if has_custom {
        let base = match cfg.palette.clone() {
            PaletteId::Custom(existing) => existing,
            _ => CustomPalette {
                surface: "#1F4A3C".to_string(),
                minor: "#3D6C5D".to_string(),
                major: "#E8EFEA".to_string(),
                border: "#E8EFEA".to_string(),
                guide: "#9CC5B5".to_string(),
                text: "#E8EFEA".to_string(),
                shadow_tint: None,
            },
        };
        cfg.palette = PaletteId::Custom(CustomPalette {
            surface: args.custom_surface.clone().unwrap_or(base.surface),
            minor: args.custom_minor.clone().unwrap_or(base.minor),
            major: args.custom_major.clone().unwrap_or(base.major),
            border: args.custom_border.clone().unwrap_or(base.border),
            guide: args.custom_guide.clone().unwrap_or(base.guide),
            text: args.custom_text.clone().unwrap_or(base.text),
            shadow_tint: args.custom_shadow_tint.clone().or(base.shadow_tint),
        });
    }

    if let Some(cell_px) = args.cell_px {
        cfg.target_cell_px = cell_px;
    }
    if let Some(physical) = args.physical_1to1 {
        cfg.alignment_mode = if physical {
            AlignmentMode::PhysicalOneToOne
        } else {
            AlignmentMode::PixelPerfectSymmetric
        };
    }
    if args.metric {
        cfg.measurement_system = MeasurementSystem::Metric;
    } else if args.imperial {
        cfg.measurement_system = MeasurementSystem::Imperial;
    }
    if let Some(rulers) = args.rulers {
        cfg.ruler_placement = match rulers {
            RulersArg::All => RulerPlacement::AllFour,
            RulersArg::TopLeft => RulerPlacement::TopLeft,
            RulersArg::None => RulerPlacement::None,
        };
    }
    if let Some(variant) = args.variant {
        cfg.grid_variant = match variant {
            VariantArg::Lines => GridVariant::Lines,
            VariantArg::Crosshairs => GridVariant::Crosshairs,
            VariantArg::Dots => GridVariant::Dots,
        };
    }
    if let Some(guides) = args.angle_guides {
        cfg.show_angle_guides = guides;
    }
    if !args.paper_guides.is_empty() {
        cfg.paper_guides = args
            .paper_guides
            .iter()
            .map(|g| match g {
                PaperGuideArg::A4 => PaperGuide::A4,
                PaperGuideArg::A5 => PaperGuide::A5,
                PaperGuideArg::A6 => PaperGuide::A6,
                PaperGuideArg::UsLetter => PaperGuide::UsLetter,
                PaperGuideArg::Frame16x9 => PaperGuide::Frame16x9,
                PaperGuideArg::Frame4x3 => PaperGuide::Frame4x3,
            })
            .collect();
    }
    if let Some(stamp) = &args.stamp {
        cfg.corner_stamp = if stamp.is_empty() {
            None
        } else {
            Some(stamp.clone())
        };
    }
    if let Some(oled) = args.oled_shift {
        cfg.oled_shift.enabled = oled;
    }
    if let Some(solar) = args.solar_sync {
        cfg.solar_sync.enabled = solar;
    }
    if let Some(debug) = args.debug_overlay {
        cfg.debug_overlay = debug;
    }
    if let Some(app_mode) = args.app_mode {
        cfg.app_mode = match app_mode {
            AppModeArg::CuttingMat => AppMode::CuttingMat,
            AppModeArg::SwissCalendar => AppMode::SwissCalendar,
            AppModeArg::Hybrid => AppMode::Hybrid,
        };
    }
    if let Some(style) = args.calendar_style {
        cfg.calendar.style = match style {
            CalendarStyleArg::Auto => CalendarStyle::Auto,
            CalendarStyleArg::Style1 => CalendarStyle::Style1GeometricCrop,
            CalendarStyleArg::Style2 => CalendarStyle::Style2EditorialRuled,
            CalendarStyleArg::Portrait => CalendarStyle::PortraitMobile,
            CalendarStyleArg::Foldable => CalendarStyle::FoldableTablet,
        };
    }
    if let Some(rule) = args.weekend_rule {
        cfg.calendar.weekend_rule = match rule {
            WeekendRuleArg::SatSun => WeekendRule::SatSun,
            WeekendRuleArg::FriSat => WeekendRule::FriSat,
        };
    }
    if let Some(today) = args.today_highlight {
        cfg.calendar.show_today_highlight = today;
    }
    if let Some(pm) = args.progress_mode {
        cfg.calendar.progress_mode = match pm {
            ProgressModeArg::Range => YearProgressMode::MonthlyRange,
            ProgressModeArg::Exact => YearProgressMode::LiveExact,
        };
    }
    if let Some(tz) = args.tz_offset_minutes {
        cfg.calendar.tz_offset_minutes = tz;
        cfg.calendar.auto_tz = false;
    }
    if let Some(raw_date) = &args.date {
        let mut parts = raw_date.split('-');
        let y = parts
            .next()
            .and_then(|s| s.parse::<i32>().ok())
            .ok_or_else(|| format!("invalid --date '{raw_date}' (expected YYYY-MM-DD)"))?;
        let m = parts
            .next()
            .and_then(|s| s.parse::<u8>().ok())
            .ok_or_else(|| format!("invalid --date '{raw_date}' (expected YYYY-MM-DD)"))?;
        let d = parts
            .next()
            .and_then(|s| s.parse::<u8>().ok())
            .ok_or_else(|| format!("invalid --date '{raw_date}' (expected YYYY-MM-DD)"))?;
        cfg.calendar.date_override = Some((y, m, d));
    }
    if let Some(clock) = args.clock {
        cfg.calendar.show_clock = clock;
    }
    if let Some(c24) = args.clock_24h {
        cfg.calendar.clock_24h = c24;
    }

    Ok(cfg.clamped())
}

fn query_cli_local_tz_offset_minutes(_now_secs: u64) -> i32 {
    #[cfg(unix)]
    {
        let Ok(file) = File::open("/etc/localtime") else {
            return 0;
        };
        let mut buf = Vec::new();
        if file.take(65_536).read_to_end(&mut buf).is_err() {
            return 0;
        }
        cuttingmat_core::parse_tzif_offset_minutes(&buf, _now_secs as i64).unwrap_or(0)
    }
    #[cfg(windows)]
    {
        let Ok(output) = std::process::Command::new("reg.exe")
            .args([
                "query",
                r"HKLM\SYSTEM\CurrentControlSet\Control\TimeZoneInformation",
                "/v",
                "ActiveTimeBias",
            ])
            .output()
        else {
            return 0;
        };
        if !output.status.success() {
            return 0;
        }
        let stdout = String::from_utf8_lossy(&output.stdout);
        for tok in stdout.split_whitespace() {
            if let Some(hex) = tok.strip_prefix("0x").or_else(|| tok.strip_prefix("0X")) {
                if let Ok(raw) = u32::from_str_radix(hex, 16) {
                    let bias = raw as i32;
                    return (-bias).clamp(-720, 840);
                }
            }
        }
        0
    }
    #[cfg(not(any(unix, windows)))]
    {
        0
    }
}

fn cmd_render(args: RenderArgs) -> Result<ExitCode, String> {
    let mut cfg = build_config_from_render_args(&args)?;
    let mut display = DisplayGeometry::new(args.monitor_id, args.width, args.height);
    display.scale_factor = args.scale;
    display.edid_width_mm = args.edid_width_mm;
    display.edid_height_mm = args.edid_height_mm;
    display.safe_insets = SafeInsets {
        top: args.safe_top,
        right: args.safe_right,
        bottom: args.safe_bottom,
        left: args.safe_left,
    };

    let mut runtime = RuntimeState::default();
    if cfg.app_mode != AppMode::CuttingMat {
        let now_secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        runtime.timestamp_secs = now_secs;
        if cfg.calendar.auto_tz {
            cfg.calendar.tz_offset_minutes = query_cli_local_tz_offset_minutes(now_secs);
        }
    }
    let mut out = render(&display, &cfg, &runtime).map_err(|e| format!("render failed: {e}"))?;
    if args.hud_preview {
        let render_ms = out.render_time_us / 1000;
        let hud_info = GlassHudInfo::from_config(&display, &cfg, &runtime, render_ms)
            .map_err(|e| format!("HUD metadata failed: {e}"))?;
        composite_glass_hud_centered(&mut out.rgba_pixels, out.width_px, out.height_px, &hud_info)
            .map_err(|e| format!("HUD composite failed: {e}"))?;
    }

    let fmt = infer_image_format(&args.output, args.format);
    let encoded = match fmt {
        ImageFormatArg::Png => encode_png(&out).map_err(|e| format!("PNG encode failed: {e}"))?,
        ImageFormatArg::Bmp => encode_bmp(&out).map_err(|e| format!("BMP encode failed: {e}"))?,
    };

    atomic_write_bytes(&args.output, &encoded)?;

    let hash_hex = state_hash_hex(&out.state_hash);
    let _ = writeln!(
        io::stdout(),
        "rendered {}x{} ({} bytes, {:.2} ms, edid={:?}, hash={})",
        out.width_px,
        out.height_px,
        encoded.len(),
        out.render_time_us as f64 / 1000.0,
        out.layout.edid_status,
        &hash_hex[..12.min(hash_hex.len())]
    );
    Ok(ExitCode::SUCCESS)
}

fn read_events_ring_buffer(path: &Path) -> Result<(Vec<Value>, bool), String> {
    let bytes = read_bounded_file(path, MAX_EVENTS_LOG_BYTES, "events log")?;
    let text = String::from_utf8_lossy(&bytes);
    let mut ring: VecDeque<Value> = VecDeque::with_capacity(MAX_DIAG_EVENTS);
    let mut truncated = false;

    for (idx, raw_line) in text.lines().enumerate() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        let parsed = match serde_json::from_str::<Value>(line) {
            Ok(v) => v,
            Err(e) => json!({
                "event": "unparseable_log_line",
                "line_number": idx + 1,
                "error": format!("{e}")
            }),
        };
        if ring.len() == MAX_DIAG_EVENTS {
            ring.pop_front();
            truncated = true;
        }
        ring.push_back(parsed);
    }

    Ok((ring.into_iter().collect(), truncated))
}

fn edid_status_label(status: EdidStatus) -> &'static str {
    match status {
        EdidStatus::Valid => "valid",
        EdidStatus::InvalidFallback => "invalid_fallback",
        EdidStatus::CalibrationOverride => "calibration_override",
        EdidStatus::LogicalDpiFallback => "logical_dpi_fallback",
    }
}

fn build_diag_bundle(
    args: &DiagArgs,
    redactor: &Redactor,
) -> Result<(Value, Value, Vec<Value>), String> {
    let (mut cfg, config_warning) = match &args.config {
        Some(path) => match load_config_strict(path) {
            Ok(c) => (c.clamped(), None),
            Err(e) => (
                MatConfig::default().clamped(),
                Some(redactor.redact_str(&e)),
            ),
        },
        None => (MatConfig::default().clamped(), None),
    };

    let mut display = DisplayGeometry::new(args.monitor_id.as_str(), args.width, args.height);
    display.scale_factor = args.scale;
    display.edid_width_mm = args.edid_width_mm;
    display.edid_height_mm = args.edid_height_mm;
    display.safe_insets = SafeInsets {
        top: args.safe_top,
        right: args.safe_right,
        bottom: args.safe_bottom,
        left: args.safe_left,
    };

    let now_secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    if cfg.calendar.auto_tz {
        cfg.calendar.tz_offset_minutes = query_cli_local_tz_offset_minutes(now_secs);
    }
    let runtime = RuntimeState {
        timestamp_secs: now_secs,
        ..RuntimeState::default()
    };
    let effective_date = resolve_effective_date(&cfg.calendar, &runtime);
    let next_midnight_utc = next_local_midnight_utc_secs(now_secs, cfg.calendar.tz_offset_minutes);
    let edid_resolved = evaluate_edid(&display, cfg.calibration);
    let layout = compute_layout(&display, &cfg, &runtime)
        .map_err(|e| format!("failed to compute diagnostic layout: {e}"))?;

    let (events, events_truncated, events_source) = match &args.events_log {
        Some(path) => {
            let (ev, trunc) = read_events_ring_buffer(path)?;
            (ev, trunc, "events_log")
        }
        None => {
            let mut synth_cfg = cfg.clone();
            synth_cfg.alignment_mode = AlignmentMode::PixelPerfectSymmetric;
            let synth_started = Instant::now();
            let synth_display = DisplayGeometry::new("diag-self-test", 320, 180);
            let synth_out = render(&synth_display, &synth_cfg, &runtime)
                .map_err(|e| format!("synthetic diagnostic self-test failed: {e}"))?;
            let elapsed_ms = synth_started.elapsed().as_secs_f64() * 1000.0;
            let event = json!({
                "event": "synthetic_self_test",
                "debounce_coalesced_count": 1,
                "cache_hit": false,
                "state_hash_prefix": &state_hash_hex(&synth_out.state_hash)[..12],
                "render_ms": (elapsed_ms * 1000.0).round() / 1000.0,
                "status": "ok"
            });
            (vec![event], false, "synthetic_self_test")
        }
    };

    let desktop_env = std::env::var("XDG_CURRENT_DESKTOP").ok();
    let session_type = std::env::var("XDG_SESSION_TYPE").ok();
    let wayland_present = std::env::var_os("WAYLAND_DISPLAY").is_some();
    let x11_present = std::env::var_os("DISPLAY").is_some();

    let safe_scale = if display.scale_factor.is_finite() && display.scale_factor > 0.0 {
        display.scale_factor as f64
    } else {
        1.0
    };

    let mut config_sanitized = cfg.redacted_summary();
    redactor.redact_json(&mut config_sanitized);

    let mut sanitized_events = events;
    if sanitized_events.len() > MAX_DIAG_EVENTS {
        let drop_count = sanitized_events.len() - MAX_DIAG_EVENTS;
        sanitized_events.drain(0..drop_count);
    }
    for ev in &mut sanitized_events {
        redactor.redact_json(ev);
    }

    let mut bundle = json!({
        "schema_version": 2,
        "gridmat_version": env!("CARGO_PKG_VERSION"),
        "active_mode": format!("{:?}", cfg.app_mode),
        "local_date": effective_date.to_iso_string(),
        "timezone_offset": format!("{:+03}:{:02}", cfg.calendar.tz_offset_minutes / 60, (cfg.calendar.tz_offset_minutes % 60).abs()),
        "next_midnight_timer_utc": next_midnight_utc,
        "calendar_style": format!("{:?}", cfg.calendar.style),
        "weekend_rule": cfg.calendar.weekend_rule.slug(),
        "environment": {
            "os": std::env::consts::OS,
            "arch": std::env::consts::ARCH,
            "session_type": session_type,
            "desktop_env": desktop_env,
            "wayland_present": wayland_present,
            "x11_present": x11_present,
        },
        "displays": [
            {
                "monitor_id_hash": display.anonymized_id(),
                "width_px": display.width_px,
                "height_px": display.height_px,
                "logical_width_px": (display.width_px as f64 / safe_scale).round() as u32,
                "logical_height_px": (display.height_px as f64 / safe_scale).round() as u32,
                "scale_factor": display.scale_factor,
                "edid_width_mm": display.edid_width_mm,
                "edid_height_mm": display.edid_height_mm,
                "edid_status": edid_status_label(edid_resolved.status),
                "ppi": edid_resolved.ppi,
                "safe_insets": {
                    "top": display.safe_insets.top,
                    "right": display.safe_insets.right,
                    "bottom": display.safe_insets.bottom,
                    "left": display.safe_insets.left,
                },
                "usable_rect": {
                    "x": layout.usable_rect.x,
                    "y": layout.usable_rect.y,
                    "width": layout.usable_rect.width,
                    "height": layout.usable_rect.height,
                },
                "mat_rect": {
                    "x": layout.mat_rect.x,
                    "y": layout.mat_rect.y,
                    "width": layout.mat_rect.width,
                    "height": layout.mat_rect.height,
                },
                "grid_rect": {
                    "x": layout.grid_rect.x,
                    "y": layout.grid_rect.y,
                    "width": layout.grid_rect.width,
                    "height": layout.grid_rect.height,
                },
                "px_per_mm": layout.px_per_mm,
                "is_oled": display.is_oled,
            }
        ],
        "config": config_sanitized.clone(),
        "config_warning": config_warning,
        "events_source": events_source,
        "events_truncated": events_truncated,
        "events": sanitized_events.clone(),
    });
    redactor.redact_json(&mut bundle);

    Ok((bundle, config_sanitized, sanitized_events))
}

fn encode_diag_zip(
    bundle: &Value,
    config_sanitized: &Value,
    events: &[Value],
) -> Result<Vec<u8>, String> {
    let cursor = io::Cursor::new(Vec::new());
    let mut writer = ZipWriter::new(cursor);
    let options = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .unix_permissions(0o600);

    let bundle_bytes = serde_json::to_vec_pretty(bundle)
        .map_err(|e| format!("failed to serialize diagnostics JSON: {e}"))?;
    writer
        .start_file("diagnostics.json", options)
        .map_err(|e| format!("failed to start diagnostics.json in zip: {e}"))?;
    writer
        .write_all(&bundle_bytes)
        .map_err(|e| format!("failed to write diagnostics.json in zip: {e}"))?;
    writer
        .write_all(b"\n")
        .map_err(|e| format!("failed to write newline in diagnostics.json: {e}"))?;

    let cfg_bytes = serde_json::to_vec_pretty(config_sanitized)
        .map_err(|e| format!("failed to serialize sanitized config JSON: {e}"))?;
    writer
        .start_file("config_sanitized.json", options)
        .map_err(|e| format!("failed to start config_sanitized.json in zip: {e}"))?;
    writer
        .write_all(&cfg_bytes)
        .map_err(|e| format!("failed to write config_sanitized.json in zip: {e}"))?;
    writer
        .write_all(b"\n")
        .map_err(|e| format!("failed to write newline in config_sanitized.json: {e}"))?;

    writer
        .start_file("events.jsonl", options)
        .map_err(|e| format!("failed to start events.jsonl in zip: {e}"))?;
    for ev in events {
        let line =
            serde_json::to_vec(ev).map_err(|e| format!("failed to serialize event line: {e}"))?;
        writer
            .write_all(&line)
            .map_err(|e| format!("failed to write event line: {e}"))?;
        writer
            .write_all(b"\n")
            .map_err(|e| format!("failed to write event newline: {e}"))?;
    }

    let finished = writer
        .finish()
        .map_err(|e| format!("failed to finalize diagnostics zip: {e}"))?;
    Ok(finished.into_inner())
}

fn cmd_diag(args: DiagArgs) -> Result<ExitCode, String> {
    let redactor = Redactor::from_env();
    let (bundle, config_sanitized, events) = build_diag_bundle(&args, &redactor)?;
    let fmt = infer_diag_format(&args.export, args.format);

    let payload = match fmt {
        DiagFormatArg::Json => {
            let mut out = serde_json::to_vec_pretty(&bundle)
                .map_err(|e| format!("failed to serialize diagnostics JSON: {e}"))?;
            out.push(b'\n');
            out
        }
        DiagFormatArg::Zip => encode_diag_zip(&bundle, &config_sanitized, &events)?,
    };

    atomic_write_bytes(&args.export, &payload)?;
    let _ = writeln!(
        io::stdout(),
        "exported diagnostics ({} bytes, {} events, format={:?})",
        payload.len(),
        events.len(),
        fmt
    );
    Ok(ExitCode::SUCCESS)
}

fn compute_stats(samples: &mut [f64]) -> (f64, f64, f64) {
    samples.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let n = samples.len();
    if n == 0 {
        return (0.0, 0.0, 0.0);
    }
    let min_ms = samples[0];
    let median_ms = if n % 2 == 1 {
        samples[n / 2]
    } else {
        (samples[n / 2 - 1] + samples[n / 2]) * 0.5
    };
    let p95_idx = ((0.95_f64 * n as f64).ceil() as usize)
        .saturating_sub(1)
        .min(n - 1);
    let p95_ms = samples[p95_idx];
    (min_ms, median_ms, p95_ms)
}

fn run_render_bench(
    name: &str,
    width_px: u32,
    height_px: u32,
    mode_label: &str,
    cfg: MatConfig,
    iterations: usize,
    budget_ms: Option<f64>,
) -> Result<BenchCaseResult, String> {
    let display = DisplayGeometry::new(format!("bench-{name}"), width_px, height_px);
    let runtime = RuntimeState::default();

    // Warm-up iteration.
    let warmup = render(&display, &cfg, &runtime)
        .map_err(|e| format!("bench warmup failed for {name}: {e}"))?;
    black_box(warmup);

    let mut samples = Vec::with_capacity(iterations);
    for _ in 0..iterations {
        let t0 = Instant::now();
        let out = render(&display, &cfg, &runtime)
            .map_err(|e| format!("bench iteration failed for {name}: {e}"))?;
        let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
        black_box(out.state_hash);
        samples.push(elapsed_ms);
    }

    let (min_ms, median_ms, p95_ms) = compute_stats(&mut samples);
    let passed = budget_ms.map_or(true, |b| median_ms <= b);
    Ok(BenchCaseResult {
        name: name.to_string(),
        width_px,
        height_px,
        mode: mode_label.to_string(),
        iterations,
        min_ms,
        median_ms,
        p95_ms,
        budget_ms,
        passed,
    })
}

fn run_cache_hit_bench(iterations: usize, budget_ms: f64) -> Result<BenchCaseResult, String> {
    let display = DisplayGeometry::new("bench-cache-hit", 3840, 2160);
    let cfg = MatConfig::default().clamped();
    let runtime = RuntimeState::default();

    let baseline = render(&display, &cfg, &runtime)
        .map_err(|e| format!("cache-hit baseline render failed: {e}"))?;
    let hash = baseline.state_hash;

    // Warm up hash check.
    let check = render_if_changed(&display, &cfg, &runtime, Some(hash))
        .map_err(|e| format!("cache-hit warmup failed: {e}"))?;
    if !matches!(check, RenderDecision::Unchanged { .. }) {
        return Err("cache-hit benchmark unexpectedly re-rendered".to_string());
    }

    let mut samples = Vec::with_capacity(iterations);
    for _ in 0..iterations {
        let t0 = Instant::now();
        for _ in 0..CACHE_HIT_ITERS_PER_SAMPLE {
            let decision = render_if_changed(&display, &cfg, &runtime, Some(hash))
                .map_err(|e| format!("cache-hit bench failed: {e}"))?;
            black_box(decision);
        }
        let elapsed_ms =
            (t0.elapsed().as_secs_f64() * 1000.0) / (CACHE_HIT_ITERS_PER_SAMPLE as f64);
        samples.push(elapsed_ms);
    }

    let (min_ms, median_ms, p95_ms) = compute_stats(&mut samples);
    Ok(BenchCaseResult {
        name: "3840x2160_cache_hit".to_string(),
        width_px: 3840,
        height_px: 2160,
        mode: "blake3_short_circuit".to_string(),
        iterations,
        min_ms,
        median_ms,
        p95_ms,
        budget_ms: Some(budget_ms),
        passed: median_ms <= budget_ms,
    })
}

fn cmd_bench(args: BenchArgs) -> Result<ExitCode, String> {
    let iters = args.iterations.max(1);

    let flat_cfg = MatConfig {
        visual_mode: VisualMode::Flat,
        ..MatConfig::default()
    }
    .clamped();
    let shadow_cfg = |profile: ShadowProfile| {
        MatConfig {
            visual_mode: VisualMode::FullShadow,
            shadow_profile: profile,
            ..MatConfig::default()
        }
        .clamped()
    };

    let cases = vec![
        run_render_bench(
            "1920x1080_flat",
            1920,
            1080,
            "flat",
            flat_cfg.clone(),
            iters,
            None,
        )?,
        run_render_bench(
            "2560x1440_flat",
            2560,
            1440,
            "flat",
            flat_cfg.clone(),
            iters,
            None,
        )?,
        run_render_bench(
            "3840x2160_flat",
            3840,
            2160,
            "flat",
            flat_cfg.clone(),
            iters,
            Some(25.0),
        )?,
        run_render_bench(
            "3840x2160_shadow_blinds",
            3840,
            2160,
            "shadow:blinds",
            shadow_cfg(ShadowProfile::WindowBlinds),
            iters,
            Some(60.0),
        )?,
        run_render_bench(
            "3840x2160_shadow_canopy",
            3840,
            2160,
            "shadow:canopy",
            shadow_cfg(ShadowProfile::BotanicalCanopy),
            iters,
            Some(60.0),
        )?,
        run_render_bench(
            "3840x2160_shadow_vignette",
            3840,
            2160,
            "shadow:vignette",
            shadow_cfg(ShadowProfile::StudioVignette),
            iters,
            Some(60.0),
        )?,
        run_render_bench(
            "3840x2160_swiss_dappled",
            3840,
            2160,
            "swiss:diagonal_dappled",
            MatConfig {
                app_mode: AppMode::SwissCalendar,
                visual_mode: VisualMode::FullShadow,
                shadow_profile: ShadowProfile::DiagonalDappled,
                palette: PaletteId::SwissVermilion,
                ..MatConfig::default()
            }
            .clamped(),
            iters,
            Some(60.0),
        )?,
        run_cache_hit_bench(iters, 0.05)?,
        run_render_bench("7680x2160_flat", 7680, 2160, "flat", flat_cfg, iters, None)?,
    ];

    let all_passed = cases.iter().all(|c| c.passed);
    let report = BenchReport {
        gridmat_version: env!("CARGO_PKG_VERSION").to_string(),
        all_passed,
        cases,
    };

    if args.json {
        let json = serde_json::to_string_pretty(&report)
            .map_err(|e| format!("failed to serialize bench report: {e}"))?;
        let _ = writeln!(io::stdout(), "{json}");
    } else {
        let _ = writeln!(
            io::stdout(),
            "{:<28} {:<11} {:>9} {:>9} {:>9} {:>10}  STATUS",
            "BENCHMARK",
            "SIZE",
            "MIN(ms)",
            "MED(ms)",
            "P95(ms)",
            "BUDGET"
        );
        for c in &report.cases {
            let budget_str = match c.budget_ms {
                Some(b) => format!("<={b:.2}ms"),
                None => "-".to_string(),
            };
            let status = if c.budget_ms.is_none() {
                "INFO"
            } else if c.passed {
                "PASS"
            } else {
                "FAIL"
            };
            let _ = writeln!(
                io::stdout(),
                "{:<28} {:<11} {:>9.4} {:>9.4} {:>9.4} {:>10}  {status}",
                c.name,
                format!("{}x{}", c.width_px, c.height_px),
                c.min_ms,
                c.median_ms,
                c.p95_ms,
                budget_str
            );
        }
    }

    if args.assert_budgets && !all_passed {
        return Ok(ExitCode::FAILURE);
    }
    Ok(ExitCode::SUCCESS)
}

fn cmd_calendar_dump(args: CalendarDumpArgs) -> Result<ExitCode, String> {
    let from = args.from_year.clamp(1970, 9999);
    let to = args.to_year.clamp(from, 9999);
    let mut sat_sun = Vec::new();
    let mut fri_sat = Vec::new();

    for year in from..=to {
        for month in 1..=12u8 {
            let d = LocalDate::clamped(year, month, 1);
            sat_sun.push(compute_month_summary(d, WeekendRule::SatSun));
            fri_sat.push(compute_month_summary(d, WeekendRule::FriSat));
        }
    }

    let payload = json!({
        "sat_sun": sat_sun,
        "fri_sat": fri_sat,
    });
    let text = serde_json::to_string(&payload)
        .map_err(|e| format!("failed to serialize calendar dump: {e}"))?;
    let _ = writeln!(io::stdout(), "{text}");
    Ok(ExitCode::SUCCESS)
}

fn cmd_palettes(args: PalettesArgs) -> Result<ExitCode, String> {
    let mut palettes = curated_palette_metadata();
    palettes.extend(swiss_palette_metadata());
    if args.json {
        let items: Vec<Value> = palettes
            .iter()
            .map(|p| {
                json!({
                    "id": p.id,
                    "name": p.name,
                    "surface_hex": p.surface_hex,
                    "minor_hex": p.minor_hex,
                    "major_hex": p.major_hex,
                    "is_dark": p.is_dark,
                    "wcag_contrast_ratio": p.wcag_contrast_ratio,
                })
            })
            .collect();
        let text = serde_json::to_string_pretty(&items)
            .map_err(|e| format!("failed to format palette JSON: {e}"))?;
        let _ = writeln!(io::stdout(), "{text}");
    } else {
        let _ = writeln!(
            io::stdout(),
            "{:<22} {:<22} {:<9} {:<9} {:<9} {:<6} {:>7}",
            "ID",
            "NAME",
            "SURFACE",
            "MINOR",
            "MAJOR",
            "DARK",
            "WCAG"
        );
        for p in &palettes {
            let _ = writeln!(
                io::stdout(),
                "{:<22} {:<22} {:<9} {:<9} {:<9} {:<6} {:>6.2}:1",
                p.id,
                p.name,
                p.surface_hex,
                p.minor_hex,
                p.major_hex,
                if p.is_dark { "yes" } else { "no" },
                p.wcag_contrast_ratio
            );
        }
    }
    Ok(ExitCode::SUCCESS)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use zip::ZipArchive;

    #[test]
    fn redacts_home_and_username_across_strings_and_json() {
        let redactor = Redactor::new(
            vec![
                "/home/alice_dev/".to_string(),
                r"C:\Users\bob_qa".to_string(),
            ],
            vec![
                "alice_dev".to_string(),
                "bob_qa".to_string(),
                "al".to_string(),
            ],
        );

        let raw = "path=/home/alice_dev/.cache/gridmat user=alice_dev short=al word=total win=C:\\Users\\bob_qa\\AppData";
        let clean = redactor.redact_str(raw);
        assert!(
            !clean.contains("/home/alice_dev"),
            "leaked POSIX home: {clean}"
        );
        assert!(!clean.contains("alice_dev"), "leaked username: {clean}");
        assert!(
            !clean.contains("bob_qa"),
            "leaked windows username: {clean}"
        );
        assert!(clean.contains("<HOME>"), "expected <HOME> marker: {clean}");
        assert!(clean.contains("<USER>"), "expected <USER> marker: {clean}");
        assert!(
            clean.contains("word=total"),
            "short username corrupted unrelated word: {clean}"
        );
        assert!(
            clean.contains("short=<USER>"),
            "short username not scrubbed on boundary: {clean}"
        );

        let mut payload = json!({
            "msg": "/home/alice_dev/secret.toml",
            "nested": {
                "alice_dev_key": "owner is alice_dev",
                "items": ["ok", "/home/alice_dev/logs/a.jsonl"]
            }
        });
        redactor.redact_json(&mut payload);
        let serialized = payload.to_string();
        assert!(!serialized.contains("alice_dev"), "JSON leak: {serialized}");
        assert!(
            !serialized.contains("/home/alice_dev"),
            "JSON path leak: {serialized}"
        );
    }

    #[test]
    fn cli_parses_negative_edid_and_subcommands() {
        let parsed = Cli::try_parse_from([
            "gridmat",
            "render",
            "--width",
            "1920",
            "--height",
            "1080",
            "--edid-width-mm",
            "-100",
            "--edid-height-mm",
            "300",
            "--physical-1to1",
            "--paper-guide",
            "a4",
            "--paper-guide",
            "16x9",
            "--oled-shift",
            "false",
            "--mode",
            "shadow",
            "--shadow-profile",
            "canopy",
            "--palette",
            "charcoal",
            "--rulers",
            "top-left",
            "--variant",
            "crosshairs",
            "--output",
            "out.png",
        ])
        .expect("CLI should parse render flags including negative EDID");

        match parsed.command {
            Commands::Render(args) => {
                assert_eq!(args.edid_width_mm, Some(-100.0));
                assert_eq!(args.edid_height_mm, Some(300.0));
                assert_eq!(args.physical_1to1, Some(true));
                assert_eq!(args.oled_shift, Some(false));
                assert_eq!(args.paper_guides.len(), 2);
            }
            _ => panic!("expected Render command"),
        }

        let bench = Cli::try_parse_from(["gridmat", "bench", "--assert-budgets", "--json"])
            .expect("CLI should parse bench flags");
        assert!(matches!(
            bench.command,
            Commands::Bench(BenchArgs {
                assert_budgets: true,
                json: true,
                ..
            })
        ));

        let diag = Cli::try_parse_from(["gridmat", "diag", "--export", "bundle.zip"])
            .expect("CLI should parse diag flags");
        assert!(matches!(diag.command, Commands::Diag(_)));
    }

    #[test]
    fn diag_json_and_zip_export_cap_events_and_scrub_pii() {
        let dir = tempfile::tempdir().expect("tempdir");
        let events_path = dir.path().join("events.jsonl");
        let mut log_content = String::new();
        for i in 0..75 {
            log_content.push_str(&format!(
                "{{\"seq\":{i},\"path\":\"/home/qa_user/.cache/gridmat/m.png\",\"user\":\"qa_user\"}}\n"
            ));
        }
        fs::write(&events_path, log_content).expect("write events log");

        let args = DiagArgs {
            export: dir.path().join("diag.zip"),
            config: None,
            format: Some(DiagFormatArg::Zip),
            events_log: Some(events_path),
            monitor_id: "SECRET-MONITOR-SERIAL-999".to_string(),
            width: 1920,
            height: 1080,
            scale: 1.0,
            edid_width_mm: Some(530.0),
            edid_height_mm: Some(300.0),
            safe_top: 0,
            safe_right: 0,
            safe_bottom: 48,
            safe_left: 0,
        };
        let redactor = Redactor::new(
            vec!["/home/qa_user".to_string()],
            vec!["qa_user".to_string()],
        );
        let (bundle, config_sanitized, events) =
            build_diag_bundle(&args, &redactor).expect("build diag bundle");

        assert_eq!(events.len(), MAX_DIAG_EVENTS);
        assert_eq!(bundle["events_truncated"], json!(true));
        assert_eq!(events[0]["seq"], json!(25));
        assert_eq!(events[49]["seq"], json!(74));

        let bundle_text = serde_json::to_string(&bundle).expect("serialize bundle");
        assert!(
            !bundle_text.contains("qa_user"),
            "username leaked: {bundle_text}"
        );
        assert!(
            !bundle_text.contains("/home/qa_user"),
            "home leaked: {bundle_text}"
        );
        assert!(
            !bundle_text.contains("SECRET-MONITOR-SERIAL-999"),
            "raw monitor_id leaked: {bundle_text}"
        );

        let zip_bytes = encode_diag_zip(&bundle, &config_sanitized, &events).expect("encode zip");
        let zip_path = dir.path().join("diag.zip");
        atomic_write_bytes(&zip_path, &zip_bytes).expect("atomic write zip");

        let file = File::open(&zip_path).expect("open zip");
        let mut archive = ZipArchive::new(file).expect("parse zip");
        assert_eq!(archive.len(), 3);
        let mut diag_json = String::new();
        archive
            .by_name("diagnostics.json")
            .expect("diagnostics.json entry")
            .read_to_string(&mut diag_json)
            .expect("read diagnostics.json");
        assert!(!diag_json.contains("qa_user"));
        let parsed: Value = serde_json::from_str(&diag_json).expect("valid JSON inside zip");
        assert_eq!(parsed["events"].as_array().map(Vec::len), Some(50));
    }

    #[test]
    fn stats_calculation_handles_odd_samples() {
        let mut samples = [42.0, 10.0, 18.0, 12.0, 20.0];
        let (min_ms, median_ms, p95_ms) = compute_stats(&mut samples);
        assert_eq!(min_ms, 10.0);
        assert_eq!(median_ms, 18.0);
        assert_eq!(p95_ms, 42.0);
    }

    #[cfg(unix)]
    #[test]
    fn atomic_write_rejects_symlink_target() {
        let dir = tempfile::tempdir().expect("tempdir");
        let real = dir.path().join("real.txt");
        let link = dir.path().join("link.txt");
        fs::write(&real, b"keep").expect("write real");
        std::os::unix::fs::symlink(&real, &link).expect("create symlink");

        let err = atomic_write_bytes(&link, b"overwrite").expect_err("must reject symlink");
        assert!(err.contains("symlink"), "unexpected error: {err}");
        assert_eq!(fs::read(&real).expect("read real"), b"keep");
    }
}
