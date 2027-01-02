//! On-demand lightweight native `eframe` (`glow`) settings & 1:1 calibration window.
//!
//! Runs strictly in a separate `--settings` child process so the resident tray daemon
//! never loads OpenGL, EGL, GLX, or Mesa drivers.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use cuttingmat_core::{
    compute_credit_card_ppi, evaluate_edid, parse_hex_color, render, render_glass_hud_rgba,
    resolve_palette, AlignmentMode, AppMode, CalendarStyle, CalibrationProfile, CustomPalette,
    DisplayGeometry, EdidStatus, GlassHudInfo, GridVariant, MatConfig, MeasurementSystem,
    PaletteId, PaperGuide, RgbaColor, RulerPlacement, RuntimeState, ShadowProfile, ThemeMode,
    VisualMode, WeekendRule, YearProgressMode, ISO_ID1_CARD_HEIGHT_MM, ISO_ID1_CARD_WIDTH_MM,
};
use eframe::egui;

use crate::cache::{load_or_init_desktop_config, resolve_private_config_path, save_config_atomic};
use crate::platform::{
    notify_daemon_config_reload, query_local_tz_offset_minutes, query_os_dark_mode,
    query_primary_display_geometry,
};
use crate::telemetry::redact_pii;

const PREVIEW_WIDTH: u32 = 1280;
const PREVIEW_HEIGHT: u32 = 720;
const MM_PER_INCH: f64 = 25.4;
const CARD_WIDTH_MIN_PX: f64 = 135.0;
const CARD_WIDTH_MAX_PX: f64 = 1200.0;
const JETBRAINS_MONO_TTF: &[u8] =
    include_bytes!("../../cuttingmat-core/assets/fonts/JetBrainsMono-Regular.ttf");

// Neutral matte-graphite design tokens (zero bluish slate, zero neon chrome).
const BG_CANVAS: egui::Color32 = egui::Color32::from_rgb(0x0E, 0x0E, 0x10);
const BG_INSPECTOR: egui::Color32 = egui::Color32::from_rgb(0x14, 0x14, 0x17);
const BG_TRACK: egui::Color32 = egui::Color32::from_rgb(0x1A, 0x1A, 0x1F);
const BG_CONTROL: egui::Color32 = egui::Color32::from_rgb(0x1D, 0x1D, 0x22);
const BG_CONTROL_HOVER: egui::Color32 = egui::Color32::from_rgb(0x25, 0x25, 0x2C);
const BG_CONTROL_ACTIVE: egui::Color32 = egui::Color32::from_rgb(0x2E, 0x2E, 0x37);
const BORDER_HAIRLINE: egui::Color32 = egui::Color32::from_rgb(0x23, 0x23, 0x28);
const BORDER_CONTROL: egui::Color32 = egui::Color32::from_rgb(0x32, 0x32, 0x3A);
const BORDER_ACTIVE: egui::Color32 = egui::Color32::from_rgb(0x4A, 0x4A, 0x56);
const TEXT_PRIMARY: egui::Color32 = egui::Color32::from_rgb(0xF2, 0xF2, 0xF4);
const TEXT_SECONDARY: egui::Color32 = egui::Color32::from_rgb(0x98, 0x98, 0xA2);
const TEXT_MUTED: egui::Color32 = egui::Color32::from_rgb(0x63, 0x63, 0x6C);
const DOT_OK: egui::Color32 = egui::Color32::from_rgb(0x30, 0xD1, 0x58);
const DOT_WARN: egui::Color32 = egui::Color32::from_rgb(0xFF, 0xD6, 0x0A);
const DOT_ERR: egui::Color32 = egui::Color32::from_rgb(0xFF, 0x45, 0x3A);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InspectorTab {
    Theme,
    Layout,
    Grid,
    Calibrate,
}

struct ShowcasePreset {
    title: &'static str,
    tag: &'static str,
    app_mode: AppMode,
    cal_style: CalendarStyle,
    pal_idx: usize,
    vis_mode: VisualMode,
    sh_prof: ShadowProfile,
    today: bool,
}

const SHOWCASE_PRESETS: [ShowcasePreset; 5] = [
    ShowcasePreset {
        title: "Swiss Vermilion",
        tag: "Style 1",
        app_mode: AppMode::SwissCalendar,
        cal_style: CalendarStyle::Style1GeometricCrop,
        pal_idx: 5,
        vis_mode: VisualMode::FullShadow,
        sh_prof: ShadowProfile::DiagonalDappled,
        today: true,
    },
    ShowcasePreset {
        title: "Swiss Obsidian",
        tag: "Style 2",
        app_mode: AppMode::SwissCalendar,
        cal_style: CalendarStyle::Style2EditorialRuled,
        pal_idx: 7,
        vis_mode: VisualMode::FullShadow,
        sh_prof: ShadowProfile::DiagonalDappled,
        today: true,
    },
    ShowcasePreset {
        title: "Hybrid OLED Black",
        tag: "Hybrid",
        app_mode: AppMode::Hybrid,
        cal_style: CalendarStyle::Style2EditorialRuled,
        pal_idx: 8,
        vis_mode: VisualMode::Flat,
        sh_prof: ShadowProfile::WindowBlinds,
        today: true,
    },
    ShowcasePreset {
        title: "Swiss Forest",
        tag: "Auto",
        app_mode: AppMode::SwissCalendar,
        cal_style: CalendarStyle::Auto,
        pal_idx: 6,
        vis_mode: VisualMode::FullShadow,
        sh_prof: ShadowProfile::DiagonalDappled,
        today: true,
    },
    ShowcasePreset {
        title: "Classic Craft Green",
        tag: "Mat",
        app_mode: AppMode::CuttingMat,
        cal_style: CalendarStyle::Auto,
        pal_idx: 0,
        vis_mode: VisualMode::FullShadow,
        sh_prof: ShadowProfile::WindowBlinds,
        today: false,
    },
];

struct CuratedSwatchMeta {
    short_name: &'static str,
    hex: &'static str,
    accent_dot: Option<egui::Color32>,
}

const CURATED_SWATCHES: [CuratedSwatchMeta; 9] = [
    CuratedSwatchMeta {
        short_name: "Craft Green",
        hex: "#1F4A3C",
        accent_dot: None,
    },
    CuratedSwatchMeta {
        short_name: "Charcoal",
        hex: "#181A1C",
        accent_dot: None,
    },
    CuratedSwatchMeta {
        short_name: "Cream",
        hex: "#EAE5DC",
        accent_dot: None,
    },
    CuratedSwatchMeta {
        short_name: "Slate Blue",
        hex: "#1E2D3B",
        accent_dot: None,
    },
    CuratedSwatchMeta {
        short_name: "Terracotta",
        hex: "#6E3B30",
        accent_dot: None,
    },
    CuratedSwatchMeta {
        short_name: "Vermilion",
        hex: "#D94226",
        accent_dot: None,
    },
    CuratedSwatchMeta {
        short_name: "Forest",
        hex: "#1F3B2C",
        accent_dot: None,
    },
    CuratedSwatchMeta {
        short_name: "Obsidian+",
        hex: "#111214",
        accent_dot: Some(egui::Color32::from_rgb(0xD9, 0x42, 0x26)),
    },
    CuratedSwatchMeta {
        short_name: "OLED Black",
        hex: "#000000",
        accent_dot: None,
    },
];

const ALL_PAPER_GUIDES: [(PaperGuide, &str); 6] = [
    (PaperGuide::A4, "A4"),
    (PaperGuide::A5, "A5"),
    (PaperGuide::A6, "A6"),
    (PaperGuide::UsLetter, "Letter"),
    (PaperGuide::Frame16x9, "16:9"),
    (PaperGuide::Frame4x3, "4:3"),
];

const SHADOW_PROFILES: [(ShadowProfile, &str); 4] = [
    (ShadowProfile::DiagonalDappled, "Dappled"),
    (ShadowProfile::WindowBlinds, "Window Blinds"),
    (ShadowProfile::BotanicalCanopy, "Botanical"),
    (ShadowProfile::StudioVignette, "Vignette"),
];

/// Launches the standalone `eframe` settings configurator window.
pub fn run_settings_ui() -> Result<(), String> {
    let config_path = resolve_private_config_path().map_err(|e| e.to_string())?;
    let (config, warning) = load_or_init_desktop_config(&config_path);

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("GridMat")
            .with_inner_size([1140.0, 700.0])
            .with_min_inner_size([880.0, 560.0]),
        ..Default::default()
    };

    eframe::run_native(
        "GridMat Settings",
        options,
        Box::new(move |cc| {
            install_instrument_theme(&cc.egui_ctx);
            Ok(Box::new(SettingsApp::new(config, config_path, warning)))
        }),
    )
    .map_err(|e| format!("settings window failed: {e}"))
}

/// Launches a centered frameless transparent glassmorphism popup that auto-closes after 1.9 s.
pub fn run_glass_hud_popup() -> Result<(), String> {
    let config_path = resolve_private_config_path().map_err(|e| e.to_string())?;
    let (mut config, _) = load_or_init_desktop_config(&config_path);
    if config.calendar.auto_tz {
        config.calendar.tz_offset_minutes = query_local_tz_offset_minutes();
    }
    let now_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let runtime = RuntimeState {
        os_dark_mode: query_os_dark_mode(),
        timestamp_secs: now_secs,
        reduced_motion: false,
        low_power_mode: false,
    };
    let display = DisplayGeometry::new("hud-primary", 1920, 1080);
    let info =
        GlassHudInfo::from_config(&display, &config, &runtime, 0).map_err(|e| e.to_string())?;
    let (hud_w, hud_h, hud_rgba) = render_glass_hud_rgba(&info).map_err(|e| e.to_string())?;

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("GridMat Live Update")
            .with_inner_size([hud_w as f32, hud_h as f32])
            .with_decorations(false)
            .with_transparent(true)
            .with_always_on_top()
            .with_mouse_passthrough(true)
            .with_active(false)
            .with_resizable(false),
        ..Default::default()
    };

    eframe::run_native(
        "GridMat HUD",
        options,
        Box::new(move |_cc| Ok(Box::new(HudPopupApp::new(hud_w, hud_h, hud_rgba)))),
    )
    .map_err(|e| format!("hud popup failed: {e}"))
}

fn install_instrument_theme(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        "jetbrains_mono".to_owned(),
        Arc::new(egui::FontData::from_static(JETBRAINS_MONO_TTF)),
    );
    if let Some(mono) = fonts.families.get_mut(&egui::FontFamily::Monospace) {
        mono.insert(0, "jetbrains_mono".to_owned());
    }
    ctx.set_fonts(fonts);

    let mut style = (*ctx.global_style()).clone();
    style.animation_time = 0.12;
    style.spacing.item_spacing = egui::vec2(6.0, 6.0);
    style.spacing.button_padding = egui::vec2(10.0, 5.0);
    style.spacing.window_margin = egui::Margin::same(0);
    style.spacing.scroll.bar_width = 5.0;
    style.spacing.scroll.floating = true;
    style.spacing.slider_width = 140.0;
    style.spacing.combo_height = 240.0;
    ctx.set_global_style(style);

    let mut visuals = egui::Visuals::dark();
    visuals.override_text_color = Some(TEXT_PRIMARY);
    visuals.panel_fill = BG_CANVAS;
    visuals.window_fill = BG_INSPECTOR;
    visuals.extreme_bg_color = BG_TRACK;
    visuals.faint_bg_color = BG_CONTROL;
    visuals.window_stroke = egui::Stroke::new(1.0, BORDER_HAIRLINE);
    visuals.window_corner_radius = egui::CornerRadius::same(8);
    visuals.menu_corner_radius = egui::CornerRadius::same(6);
    visuals.selection.bg_fill = BG_CONTROL_ACTIVE;
    visuals.selection.stroke = egui::Stroke::new(1.0, TEXT_PRIMARY);
    visuals.hyperlink_color = TEXT_PRIMARY;
    visuals.warn_fg_color = DOT_WARN;
    visuals.error_fg_color = DOT_ERR;
    visuals.handle_shape = egui::style::HandleShape::Circle;
    visuals.slider_trailing_fill = true;

    visuals.widgets.noninteractive.bg_fill = BG_INSPECTOR;
    visuals.widgets.noninteractive.weak_bg_fill = BG_INSPECTOR;
    visuals.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0, BORDER_HAIRLINE);
    visuals.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0, TEXT_SECONDARY);
    visuals.widgets.noninteractive.corner_radius = egui::CornerRadius::same(6);

    visuals.widgets.inactive.bg_fill = BG_CONTROL;
    visuals.widgets.inactive.weak_bg_fill = BG_CONTROL;
    visuals.widgets.inactive.bg_stroke = egui::Stroke::new(1.0, BORDER_CONTROL);
    visuals.widgets.inactive.fg_stroke = egui::Stroke::new(1.0, TEXT_PRIMARY);
    visuals.widgets.inactive.corner_radius = egui::CornerRadius::same(6);

    visuals.widgets.hovered.bg_fill = BG_CONTROL_HOVER;
    visuals.widgets.hovered.weak_bg_fill = BG_CONTROL_HOVER;
    visuals.widgets.hovered.bg_stroke = egui::Stroke::new(1.0, BORDER_ACTIVE);
    visuals.widgets.hovered.fg_stroke = egui::Stroke::new(1.0, TEXT_PRIMARY);
    visuals.widgets.hovered.corner_radius = egui::CornerRadius::same(6);

    visuals.widgets.active.bg_fill = BG_CONTROL_ACTIVE;
    visuals.widgets.active.weak_bg_fill = BG_CONTROL_ACTIVE;
    visuals.widgets.active.bg_stroke = egui::Stroke::new(1.0, TEXT_SECONDARY);
    visuals.widgets.active.fg_stroke = egui::Stroke::new(1.0, TEXT_PRIMARY);
    visuals.widgets.active.corner_radius = egui::CornerRadius::same(6);

    visuals.widgets.open.bg_fill = BG_CONTROL_HOVER;
    visuals.widgets.open.weak_bg_fill = BG_CONTROL_HOVER;
    visuals.widgets.open.bg_stroke = egui::Stroke::new(1.0, BORDER_ACTIVE);
    visuals.widgets.open.fg_stroke = egui::Stroke::new(1.0, TEXT_PRIMARY);
    visuals.widgets.open.corner_radius = egui::CornerRadius::same(6);

    ctx.set_visuals(visuals);
}

struct HudPopupApp {
    hud_w: usize,
    hud_h: usize,
    rgba: Vec<u8>,
    texture: Option<egui::TextureHandle>,
    started_at: Instant,
}

impl HudPopupApp {
    fn new(hud_w: u32, hud_h: u32, rgba: Vec<u8>) -> Self {
        Self {
            hud_w: hud_w as usize,
            hud_h: hud_h as usize,
            rgba,
            texture: None,
            started_at: Instant::now(),
        }
    }
}

impl eframe::App for HudPopupApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0, 0.0, 0.0, 0.0]
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if self.started_at.elapsed() >= Duration::from_millis(1900) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        let tex = self.texture.get_or_insert_with(|| {
            let image =
                egui::ColorImage::from_rgba_unmultiplied([self.hud_w, self.hud_h], &self.rgba);
            ctx.load_texture("gridmat-hud", image, egui::TextureOptions::LINEAR)
        });
        let elapsed_ms = self.started_at.elapsed().as_secs_f32() * 1000.0;
        let alpha = if elapsed_ms < 140.0 {
            (elapsed_ms / 140.0).clamp(0.0, 1.0)
        } else if elapsed_ms < 1660.0 {
            1.0
        } else {
            (1.0 - (elapsed_ms - 1660.0) / 240.0).clamp(0.0, 1.0)
        };
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ui, |ui| {
                let tint = egui::Color32::from_white_alpha((alpha * 255.0).round() as u8);
                let img = egui::Image::new((tex.id(), ui.available_size())).tint(tint);
                ui.add(img);
            });
        ctx.request_repaint_after(Duration::from_millis(16));
    }
}

struct SettingsApp {
    config: MatConfig,
    config_path: PathBuf,
    primary_display: DisplayGeometry,
    active_tab: InspectorTab,
    preview_zoom_100: bool,
    preview_dirty: bool,
    preview_texture: Option<egui::TextureHandle>,
    preview_error: Option<String>,
    last_render_ms: f64,
    use_custom_palette: bool,
    selected_curated: usize,
    custom_palette: CustomPalette,
    custom_shadow_hex: String,
    corner_stamp_buf: String,
    paper_flags: [bool; 6],
    card_width_px: f64,
    status_error: Option<String>,
    last_edit_at: Option<Instant>,
    sync_flash_until: Option<Instant>,
    last_preview_minute: u64,
    #[cfg(not(target_os = "windows"))]
    hud_until: Option<Instant>,
}

impl SettingsApp {
    fn new(config: MatConfig, config_path: PathBuf, warning: Option<String>) -> Self {
        let clamped = config.clamped();
        let os_dark = query_os_dark_mode();
        let active = clamped.active_palette(os_dark);
        let (use_custom_palette, selected_curated, custom_palette) = match active {
            PaletteId::Custom(c) => (true, 0, c.clone()),
            other => (
                false,
                index_from_curated_palette(other),
                default_custom_palette(),
            ),
        };
        let custom_shadow_hex = custom_palette
            .shadow_tint
            .clone()
            .unwrap_or_else(|| "#0A0F0D".to_string());
        let corner_stamp_buf = clamped.corner_stamp.clone().unwrap_or_default();
        let mut paper_flags = [false; 6];
        for (idx, (guide, _)) in ALL_PAPER_GUIDES.iter().enumerate() {
            paper_flags[idx] = clamped.paper_guides.contains(guide);
        }
        let primary_display = query_primary_display_geometry();
        let default_card_px = {
            let scale = evaluate_edid(&primary_display, clamped.calibration);
            (scale.px_per_mm * ISO_ID1_CARD_WIDTH_MM).clamp(CARD_WIDTH_MIN_PX, CARD_WIDTH_MAX_PX)
        };
        let card_width_px = clamped
            .calibration
            .map(|c| c.credit_card_width_px)
            .unwrap_or(default_card_px)
            .clamp(CARD_WIDTH_MIN_PX, CARD_WIDTH_MAX_PX);

        notify_daemon_config_reload();

        Self {
            config: clamped,
            config_path,
            primary_display,
            active_tab: InspectorTab::Theme,
            preview_zoom_100: false,
            preview_dirty: true,
            preview_texture: None,
            preview_error: None,
            last_render_ms: 0.0,
            use_custom_palette,
            selected_curated,
            custom_palette,
            custom_shadow_hex,
            corner_stamp_buf,
            paper_flags,
            card_width_px,
            status_error: warning.map(|w| redact_pii(&w)),
            last_edit_at: None,
            sync_flash_until: None,
            last_preview_minute: 0,
            #[cfg(not(target_os = "windows"))]
            hud_until: None,
        }
    }

    fn sync_derived_fields(&mut self) {
        let chosen = if self.use_custom_palette {
            let mut custom = self.custom_palette.clone();
            let trimmed_shadow = self.custom_shadow_hex.trim();
            custom.shadow_tint = if trimmed_shadow.is_empty() {
                None
            } else {
                Some(trimmed_shadow.to_string())
            };
            if self.config.theme_mode == ThemeMode::AutoOs {
                self.config.theme_mode = ThemeMode::Dark;
            }
            PaletteId::Custom(custom)
        } else {
            curated_palette_from_index(self.selected_curated)
        };
        if !(self.config.theme_mode == ThemeMode::AutoOs && !self.use_custom_palette) {
            self.config.palette = chosen.clone();
            self.config.dark_palette = chosen.clone();
            self.config.light_palette = chosen;
        }

        self.config.paper_guides = ALL_PAPER_GUIDES
            .iter()
            .enumerate()
            .filter_map(|(idx, (guide, _))| self.paper_flags[idx].then_some(*guide))
            .collect();

        let trimmed_stamp = self.corner_stamp_buf.trim();
        self.config.corner_stamp = if trimmed_stamp.is_empty() {
            None
        } else {
            Some(trimmed_stamp.chars().take(64).collect())
        };

        if self.config.calibration.is_some() {
            self.config.calibration = Some(CalibrationProfile {
                credit_card_width_px: self.card_width_px,
            });
        }
    }

    fn apply_preset(&mut self, preset: &ShowcasePreset) {
        self.config.app_mode = preset.app_mode;
        self.config.calendar.style = preset.cal_style;
        self.config.calendar.show_today_highlight = preset.today;
        self.config.visual_mode = preset.vis_mode;
        self.config.shadow_profile = preset.sh_prof;
        self.config.theme_mode = ThemeMode::Dark;
        self.use_custom_palette = false;
        self.selected_curated = preset.pal_idx;
    }

    fn refresh_preview_if_dirty(&mut self, ctx: &egui::Context) {
        if !self.preview_dirty {
            return;
        }
        self.preview_dirty = false;
        self.sync_derived_fields();

        let display = DisplayGeometry {
            monitor_id: "preview".to_string(),
            width_px: PREVIEW_WIDTH,
            height_px: PREVIEW_HEIGHT,
            scale_factor: 1.0,
            edid_width_mm: Some(597.0),
            edid_height_mm: Some(336.0),
            safe_insets: Default::default(),
            dpi_override: None,
            is_oled: false,
        };
        let now_secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        self.last_preview_minute = now_secs / 60;
        let runtime = RuntimeState {
            os_dark_mode: query_os_dark_mode(),
            timestamp_secs: now_secs,
            reduced_motion: false,
            low_power_mode: false,
        };

        let mut preview_cfg = self.config.clone();
        if preview_cfg.calendar.auto_tz {
            preview_cfg.calendar.tz_offset_minutes = query_local_tz_offset_minutes();
        }

        match render(&display, &preview_cfg, &runtime) {
            Ok(out) => {
                self.last_render_ms = out.render_time_us as f64 / 1000.0;
                let image = egui::ColorImage::from_rgba_unmultiplied(
                    [out.width_px as usize, out.height_px as usize],
                    &out.rgba_pixels,
                );
                match &mut self.preview_texture {
                    Some(handle) => handle.set(image, egui::TextureOptions::LINEAR),
                    None => {
                        self.preview_texture = Some(ctx.load_texture(
                            "mat-preview",
                            image,
                            egui::TextureOptions::LINEAR,
                        ));
                    }
                }
                self.preview_error = None;
            }
            Err(err) => {
                self.preview_error = Some(redact_pii(&err.to_string()));
            }
        }
    }

    fn save_config(&mut self) {
        self.sync_derived_fields();
        let clamped = self.config.clamped();
        match save_config_atomic(&self.config_path, &clamped) {
            Ok(_) => {
                self.config = clamped;
                notify_daemon_config_reload();
                self.status_error = None;
                self.sync_flash_until = Some(Instant::now() + Duration::from_millis(1200));
            }
            Err(err) => {
                self.status_error = Some(format!("Save failed: {}", redact_pii(&err.to_string())));
            }
        }
    }

    fn render_inspector_header(&mut self, ui: &mut egui::Ui) -> bool {
        let mut reset_clicked = false;
        let now = Instant::now();

        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new("GridMat")
                    .size(14.5)
                    .strong()
                    .color(TEXT_PRIMARY),
            );

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if link_button(ui, "Reset") {
                    reset_clicked = true;
                }
                ui.add_space(6.0);

                let (dot_color, label_text) = if self.status_error.is_some() {
                    (DOT_ERR, "Error".to_string())
                } else if self.last_edit_at.is_some() {
                    (DOT_WARN, "Saving…".to_string())
                } else if self.sync_flash_until.is_some_and(|u| now < u) {
                    (DOT_OK, "Synced".to_string())
                } else {
                    (DOT_OK, format!("{:.1} ms", self.last_render_ms))
                };

                ui.label(
                    egui::RichText::new(label_text)
                        .monospace()
                        .size(10.5)
                        .color(TEXT_SECONDARY),
                );
                let (dot_rect, _) =
                    ui.allocate_exact_size(egui::vec2(6.0, 6.0), egui::Sense::hover());
                ui.painter()
                    .circle_filled(dot_rect.center(), 2.8, dot_color);
            });
        });

        ui.add_space(8.0);
        let tabs = [
            (InspectorTab::Theme, "Theme"),
            (InspectorTab::Layout, "Layout"),
            (InspectorTab::Grid, "Grid"),
            (InspectorTab::Calibrate, "Calibrate"),
        ];
        let _ = segmented_control(ui, "inspector_tabs", &mut self.active_tab, &tabs);

        if reset_clicked {
            self.apply_preset(&SHOWCASE_PRESETS[0]);
            self.config.calibration = None;
            self.config.alignment_mode = AlignmentMode::PixelPerfectSymmetric;
            self.config.grain_opacity = MatConfig::default().grain_opacity;
            return true;
        }
        false
    }

    fn render_tab_theme(&mut self, ui: &mut egui::Ui) -> bool {
        let mut changed = false;

        section_heading(ui, "Presets");
        let active_preset =
            active_preset_index(&self.config, self.use_custom_palette, self.selected_curated);
        for (idx, preset) in SHOWCASE_PRESETS.iter().enumerate() {
            if preset_list_row(ui, preset, active_preset == Some(idx)) {
                self.apply_preset(preset);
                changed = true;
            }
        }

        section_divider(ui);
        section_heading(ui, "Palette");
        let allow_curated = !self.use_custom_palette && self.config.theme_mode != ThemeMode::AutoOs;
        if let Some(clicked_idx) = palette_swatch_grid(ui, allow_curated, self.selected_curated) {
            self.use_custom_palette = false;
            self.selected_curated = clicked_idx;
            self.config.theme_mode = ThemeMode::Dark;
            changed = true;
        }

        section_divider(ui);
        let mut auto_os = self.config.theme_mode == ThemeMode::AutoOs;
        if property_toggle_row(ui, "Follow OS Appearance", &mut auto_os) {
            self.config.theme_mode = if auto_os {
                ThemeMode::AutoOs
            } else {
                ThemeMode::Dark
            };
            if auto_os {
                self.use_custom_palette = false;
            }
            changed = true;
        }

        if self.config.theme_mode == ThemeMode::AutoOs {
            ui.add_space(2.0);
            let mut light_idx = index_from_curated_palette(&self.config.light_palette);
            let mut dark_idx = index_from_curated_palette(&self.config.dark_palette);
            property_row(ui, "Light Mode", |ui| {
                egui::ComboBox::from_id_salt("os_light_pal")
                    .width(150.0)
                    .selected_text(CURATED_SWATCHES[light_idx.min(8)].short_name)
                    .show_ui(ui, |ui| {
                        for (idx, meta) in CURATED_SWATCHES.iter().enumerate() {
                            if ui
                                .selectable_value(&mut light_idx, idx, meta.short_name)
                                .changed()
                            {
                                self.config.light_palette = curated_palette_from_index(light_idx);
                                changed = true;
                            }
                        }
                    });
            });
            property_row(ui, "Dark Mode", |ui| {
                egui::ComboBox::from_id_salt("os_dark_pal")
                    .width(150.0)
                    .selected_text(CURATED_SWATCHES[dark_idx.min(8)].short_name)
                    .show_ui(ui, |ui| {
                        for (idx, meta) in CURATED_SWATCHES.iter().enumerate() {
                            if ui
                                .selectable_value(&mut dark_idx, idx, meta.short_name)
                                .changed()
                            {
                                self.config.dark_palette = curated_palette_from_index(dark_idx);
                                changed = true;
                            }
                        }
                    });
            });
        }

        if property_toggle_row(ui, "Custom Hex Colors", &mut self.use_custom_palette) {
            if self.use_custom_palette {
                self.config.theme_mode = ThemeMode::Dark;
            }
            changed = true;
        }

        if self.use_custom_palette {
            ui.add_space(4.0);
            changed |= hex_input_row(ui, "Surface", &mut self.custom_palette.surface);
            changed |= hex_input_row(ui, "Minor Grid", &mut self.custom_palette.minor);
            changed |= hex_input_row(ui, "Major Grid", &mut self.custom_palette.major);
            changed |= hex_input_row(ui, "Border", &mut self.custom_palette.border);
            changed |= hex_input_row(ui, "Guide", &mut self.custom_palette.guide);
            changed |= hex_input_row(ui, "Text", &mut self.custom_palette.text);
            changed |= hex_input_row(ui, "Shadow", &mut self.custom_shadow_hex);
        }

        changed
    }

    fn render_tab_layout(&mut self, ui: &mut egui::Ui) -> bool {
        let mut changed = false;

        section_heading(ui, "Mode");
        let modes = [
            (AppMode::CuttingMat, "Cutting Mat"),
            (AppMode::SwissCalendar, "Calendar"),
            (AppMode::Hybrid, "Hybrid"),
        ];
        changed |= segmented_control(ui, "mode_seg", &mut self.config.app_mode, &modes);

        if self.config.app_mode != AppMode::CuttingMat {
            section_divider(ui);
            section_heading(ui, "Swiss Calendar");

            let style_label = calendar_style_display(self.config.calendar.style);
            property_row(ui, "Style", |ui| {
                egui::ComboBox::from_id_salt("cal_style_combo")
                    .width(168.0)
                    .selected_text(style_label)
                    .show_ui(ui, |ui| {
                        for (val, label) in [
                            (CalendarStyle::Auto, "Auto Adaptive"),
                            (CalendarStyle::Style1GeometricCrop, "Style 1 · Crop"),
                            (CalendarStyle::Style2EditorialRuled, "Style 2 · Ruled"),
                            (CalendarStyle::PortraitMobile, "Portrait Mobile"),
                            (CalendarStyle::FoldableTablet, "Foldable / Tablet"),
                        ] {
                            changed |= ui
                                .selectable_value(&mut self.config.calendar.style, val, label)
                                .changed();
                        }
                    });
            });

            property_row(ui, "Weekends", |ui| {
                let opts = [
                    (WeekendRule::SatSun, "Sat–Sun"),
                    (WeekendRule::FriSat, "Fri–Sat"),
                ];
                ui.allocate_ui_with_layout(
                    egui::vec2(168.0, 28.0),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        changed |= segmented_control(
                            ui,
                            "weekend_seg",
                            &mut self.config.calendar.weekend_rule,
                            &opts,
                        );
                    },
                );
            });

            property_row(ui, "Year Progress", |ui| {
                let opts = [
                    (YearProgressMode::MonthlyRange, "Monthly"),
                    (YearProgressMode::LiveExact, "Exact %"),
                ];
                ui.allocate_ui_with_layout(
                    egui::vec2(168.0, 28.0),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        changed |= segmented_control(
                            ui,
                            "progress_seg",
                            &mut self.config.calendar.progress_mode,
                            &opts,
                        );
                    },
                );
            });

            changed |= property_toggle_row(
                ui,
                "Highlight Today",
                &mut self.config.calendar.show_today_highlight,
            );
            changed |= property_toggle_row(
                ui,
                "Date Stream on Tablet",
                &mut self.config.calendar.show_date_stream_on_tablet,
            );
        }

        section_divider(ui);
        section_heading(ui, "Clock");
        changed |= property_toggle_row(ui, "Show Clock", &mut self.config.calendar.show_clock);
        if self.config.calendar.show_clock {
            property_row(ui, "Format", |ui| {
                let opts = [(false, "12-Hour"), (true, "24-Hour")];
                ui.allocate_ui_with_layout(
                    egui::vec2(168.0, 28.0),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        changed |= segmented_control(
                            ui,
                            "clock_fmt_seg",
                            &mut self.config.calendar.clock_24h,
                            &opts,
                        );
                    },
                );
            });
        }

        section_divider(ui);
        section_heading(ui, "Surface & Lighting");
        let lighting = [
            (VisualMode::Flat, "Flat"),
            (VisualMode::FullShadow, "Dimensional Shadow"),
        ];
        changed |= segmented_control(ui, "surface_seg", &mut self.config.visual_mode, &lighting);

        if self.config.visual_mode == VisualMode::FullShadow {
            ui.add_space(4.0);
            let btn_w = ((ui.available_width() - 6.0) * 0.5).max(90.0);
            egui::Grid::new("shadow_pattern_grid")
                .num_columns(2)
                .spacing([6.0, 6.0])
                .show(ui, |ui| {
                    for (idx, (prof, label)) in SHADOW_PROFILES.iter().enumerate() {
                        let selected = self.config.shadow_profile == *prof;
                        if compact_option_button(ui, btn_w, label, selected) {
                            self.config.shadow_profile = *prof;
                            changed = true;
                        }
                        if idx % 2 == 1 {
                            ui.end_row();
                        }
                    }
                });

            ui.add_space(6.0);
            let angle_txt = format!("{:.0}°", self.config.shadow_angle_deg);
            let soft_txt = format!("{:.0}%", self.config.shadow_softness * 100.0);
            let opac_txt = format!("{:.0}%", self.config.shadow_opacity * 100.0);
            changed |= slider_row(
                ui,
                "Angle",
                &mut self.config.shadow_angle_deg,
                0.0..=360.0,
                angle_txt,
            );
            changed |= slider_row(
                ui,
                "Softness",
                &mut self.config.shadow_softness,
                0.0..=1.0,
                soft_txt,
            );
            changed |= slider_row(
                ui,
                "Opacity",
                &mut self.config.shadow_opacity,
                0.0..=1.0,
                opac_txt,
            );
        }

        ui.add_space(2.0);
        let grain_txt = format!("{:.1}%", self.config.grain_opacity * 100.0);
        changed |= slider_row(
            ui,
            "Grain",
            &mut self.config.grain_opacity,
            0.0..=0.04,
            grain_txt,
        );

        changed
    }

    fn render_tab_grid(&mut self, ui: &mut egui::Ui) -> bool {
        let mut changed = false;

        section_heading(ui, "Grid & Rulers");
        property_row(ui, "Pattern", |ui| {
            let opts = [
                (GridVariant::Lines, "Lines"),
                (GridVariant::Crosshairs, "Cross"),
                (GridVariant::Dots, "Dots"),
            ];
            ui.allocate_ui_with_layout(
                egui::vec2(180.0, 28.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    changed |=
                        segmented_control(ui, "grid_pat", &mut self.config.grid_variant, &opts);
                },
            );
        });

        property_row(ui, "Units", |ui| {
            let opts = [
                (MeasurementSystem::Metric, "Metric"),
                (MeasurementSystem::Imperial, "Imperial"),
            ];
            ui.allocate_ui_with_layout(
                egui::vec2(180.0, 28.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    changed |= segmented_control(
                        ui,
                        "units_seg",
                        &mut self.config.measurement_system,
                        &opts,
                    );
                },
            );
        });

        property_row(ui, "Rulers", |ui| {
            let opts = [
                (RulerPlacement::AllFour, "All"),
                (RulerPlacement::TopLeft, "Top/L"),
                (RulerPlacement::None, "None"),
            ];
            ui.allocate_ui_with_layout(
                egui::vec2(180.0, 28.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    changed |=
                        segmented_control(ui, "ruler_seg", &mut self.config.ruler_placement, &opts);
                },
            );
        });

        property_row(ui, "Scale", |ui| {
            let opts = [
                (AlignmentMode::PixelPerfectSymmetric, "Symmetric"),
                (AlignmentMode::PhysicalOneToOne, "1:1"),
            ];
            ui.allocate_ui_with_layout(
                egui::vec2(180.0, 28.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    changed |=
                        segmented_control(ui, "scale_seg", &mut self.config.alignment_mode, &opts);
                },
            );
        });

        ui.add_space(4.0);
        let mut cell_px = self.config.target_cell_px as f32;
        if slider_row(
            ui,
            "Cell Size",
            &mut cell_px,
            8.0..=512.0,
            format!("{} px", self.config.target_cell_px),
        ) {
            self.config.target_cell_px = cell_px.round().clamp(8.0, 512.0) as u32;
            changed = true;
        }

        changed |= property_toggle_row(ui, "Subdivision Ticks", &mut self.config.show_micro_ticks);
        changed |= property_toggle_row(
            ui,
            "Angle Guides (30/45/60°)",
            &mut self.config.show_angle_guides,
        );
        changed |= property_toggle_row(
            ui,
            "Center Crosshair",
            &mut self.config.show_center_crosshair,
        );

        section_divider(ui);
        section_heading(ui, "Guides & Stamp");
        let chip_w = ((ui.available_width() - 12.0) / 3.0).max(60.0);
        egui::Grid::new("guides_grid")
            .num_columns(3)
            .spacing([6.0, 6.0])
            .show(ui, |ui| {
                for (idx, (_, label)) in ALL_PAPER_GUIDES.iter().enumerate() {
                    if compact_option_button(ui, chip_w, label, self.paper_flags[idx]) {
                        self.paper_flags[idx] = !self.paper_flags[idx];
                        changed = true;
                    }
                    if idx % 3 == 2 {
                        ui.end_row();
                    }
                }
            });

        ui.add_space(6.0);
        property_row(ui, "Corner Stamp", |ui| {
            let resp = ui.add(
                egui::TextEdit::singleline(&mut self.corner_stamp_buf)
                    .hint_text("Optional label")
                    .font(egui::FontId::monospace(11.5))
                    .char_limit(64)
                    .desired_width(172.0),
            );
            if resp.changed() {
                changed = true;
            }
        });

        section_divider(ui);
        section_heading(ui, "Display & Sun");
        changed |= property_toggle_row(ui, "OLED Pixel Shift", &mut self.config.oled_shift.enabled);
        if self.config.oled_shift.enabled {
            let mut shift = self.config.oled_shift.max_shift_px as f32;
            if slider_row(
                ui,
                "Max Shift",
                &mut shift,
                0.0..=6.0,
                format!("{} px", self.config.oled_shift.max_shift_px),
            ) {
                self.config.oled_shift.max_shift_px = shift.round().clamp(0.0, 6.0) as u32;
                changed = true;
            }
        }

        changed |= property_toggle_row(
            ui,
            "Offline Solar Sync",
            &mut self.config.solar_sync.enabled,
        );
        if self.config.solar_sync.enabled {
            let mut lat = self.config.solar_sync.latitude_deg as f32;
            if slider_row(
                ui,
                "Latitude",
                &mut lat,
                -66.5..=66.5,
                format!("{:.1}°", self.config.solar_sync.latitude_deg),
            ) {
                self.config.solar_sync.latitude_deg = (lat as f64).clamp(-66.5, 66.5);
                changed = true;
            }
            let mut tz = self.config.solar_sync.tz_offset_minutes as f32;
            if slider_row(
                ui,
                "UTC Offset",
                &mut tz,
                -720.0..=840.0,
                format_utc_offset(self.config.solar_sync.tz_offset_minutes),
            ) {
                self.config.solar_sync.tz_offset_minutes = tz.round().clamp(-720.0, 840.0) as i32;
                changed = true;
            }
            ui.horizontal(|ui| {
                ui.add_space(ui.available_width() - 96.0);
                if link_button(ui, "Use Local Timezone") {
                    let local_tz = query_local_tz_offset_minutes();
                    self.config.solar_sync.tz_offset_minutes = local_tz;
                    self.config.calendar.tz_offset_minutes = local_tz;
                    changed = true;
                }
            });
        }

        changed |= property_toggle_row(ui, "Diagnostic Overlay", &mut self.config.debug_overlay);

        changed
    }

    fn render_tab_calibrate(&mut self, ui: &mut egui::Ui) -> bool {
        let mut changed = false;
        let edid_scale = evaluate_edid(&self.primary_display, None);
        let active_is_calibrated = self.config.calibration.is_some();

        ui.horizontal(|ui| {
            section_heading_inline(ui, "Display");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if link_button(ui, "Refresh") {
                    self.primary_display = query_primary_display_geometry();
                }
            });
        });
        ui.add_space(4.0);

        let status_text = match edid_scale.status {
            EdidStatus::Valid => "EDID",
            EdidStatus::CalibrationOverride => "Override",
            EdidStatus::InvalidFallback => "Fallback",
            EdidStatus::LogicalDpiFallback => "Logical",
        };
        let phys_text = match (
            self.primary_display.edid_width_mm,
            self.primary_display.edid_height_mm,
        ) {
            (Some(w), Some(h)) => format!("{w:.0} × {h:.0} mm"),
            _ => "Unknown".to_string(),
        };

        kv_row(
            ui,
            "Resolution",
            &format!(
                "{} × {} ({:.0}%)",
                self.primary_display.width_px,
                self.primary_display.height_px,
                self.primary_display.scale_factor * 100.0
            ),
        );
        kv_row(
            ui,
            "Panel",
            &format!("{phys_text} · {:.1} PPI ({status_text})", edid_scale.ppi),
        );

        section_divider(ui);
        section_heading(ui, "Physical Reference (ID-1)");
        ui.label(
            egui::RichText::new(
                "Hold a standard card (85.60 × 53.98 mm) against the outline on the right and match its width.",
            )
            .size(11.5)
            .color(TEXT_SECONDARY),
        );
        ui.add_space(8.0);

        let mut width_f32 = self.card_width_px as f32;
        if slider_row(
            ui,
            "Width",
            &mut width_f32,
            CARD_WIDTH_MIN_PX as f32..=CARD_WIDTH_MAX_PX as f32,
            format!("{:.1} px", self.card_width_px),
        ) {
            self.card_width_px = (width_f32 as f64).clamp(CARD_WIDTH_MIN_PX, CARD_WIDTH_MAX_PX);
            if active_is_calibrated {
                changed = true;
            }
        }

        ui.add_space(4.0);
        let steps = [
            (-5.0, "-5"),
            (-1.0, "-1"),
            (-0.5, "-0.5"),
            (0.5, "+0.5"),
            (1.0, "+1"),
            (5.0, "+5"),
        ];
        let step_w = ((ui.available_width() - 5.0 * 4.0) / 6.0).max(36.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for (delta, label) in steps {
                if ui
                    .add_sized(
                        [step_w, 24.0],
                        egui::Button::new(
                            egui::RichText::new(label)
                                .monospace()
                                .size(10.5)
                                .color(TEXT_PRIMARY),
                        )
                        .fill(BG_CONTROL)
                        .stroke(egui::Stroke::new(1.0, BORDER_CONTROL))
                        .corner_radius(egui::CornerRadius::same(5)),
                    )
                    .clicked()
                {
                    self.card_width_px =
                        (self.card_width_px + delta).clamp(CARD_WIDTH_MIN_PX, CARD_WIDTH_MAX_PX);
                    if active_is_calibrated {
                        changed = true;
                    }
                }
            }
        });

        ui.add_space(10.0);
        let px_per_mm = calibration_px_per_mm(self.card_width_px);
        let ppi_res = compute_credit_card_ppi(self.card_width_px);
        match ppi_res {
            Ok(ppi) => kv_row(
                ui,
                "Calibrated",
                &format!("{ppi:.1} PPI ({px_per_mm:.2} px/mm)"),
            ),
            Err(_) => kv_row(ui, "Calibrated", "Outside 40–600 PPI"),
        }
        kv_row(ui, "1 cm Pitch", &format!("{:.1} px", px_per_mm * 10.0));
        kv_row(
            ui,
            "Active Mode",
            if active_is_calibrated {
                "Manual 1:1"
            } else {
                "Auto / Symmetric"
            },
        );

        ui.add_space(12.0);
        let half_w = ((ui.available_width() - 6.0) * 0.5).max(100.0);
        ui.horizontal(|ui| {
            let apply_btn = egui::Button::new(
                egui::RichText::new("Apply 1:1 Scale")
                    .size(12.0)
                    .strong()
                    .color(BG_CANVAS),
            )
            .fill(TEXT_PRIMARY)
            .stroke(egui::Stroke::NONE)
            .corner_radius(egui::CornerRadius::same(6));
            if ui.add_enabled(ppi_res.is_ok(), apply_btn).clicked() {
                self.config.calibration = Some(CalibrationProfile {
                    credit_card_width_px: self.card_width_px,
                });
                self.config.alignment_mode = AlignmentMode::PhysicalOneToOne;
                changed = true;
            }

            let sym_btn = egui::Button::new(
                egui::RichText::new("Use Symmetric")
                    .size(12.0)
                    .color(TEXT_PRIMARY),
            )
            .fill(BG_CONTROL)
            .stroke(egui::Stroke::new(1.0, BORDER_CONTROL))
            .corner_radius(egui::CornerRadius::same(6))
            .min_size(egui::vec2(half_w.min(120.0), 26.0));
            if ui.add(sym_btn).clicked() {
                self.config.calibration = None;
                self.config.alignment_mode = AlignmentMode::PixelPerfectSymmetric;
                let scale = evaluate_edid(&self.primary_display, None);
                self.card_width_px = (scale.px_per_mm * ISO_ID1_CARD_WIDTH_MM)
                    .clamp(CARD_WIDTH_MIN_PX, CARD_WIDTH_MAX_PX);
                changed = true;
            }
        });

        changed
    }

    fn render_preview_canvas(&mut self, ui: &mut egui::Ui) -> bool {
        let mut changed = false;

        ui.vertical(|ui| {
            // Minimal quiet caption bar (zero pill clutter).
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(format!(
                        "Preview · {}×{} · {}",
                        self.primary_display.width_px,
                        self.primary_display.height_px,
                        mode_style_caption(&self.config)
                    ))
                    .size(11.5)
                    .color(TEXT_SECONDARY),
                );

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let is_shadow = self.config.visual_mode == VisualMode::FullShadow;
                    if compact_toggle_chip(ui, "Shadow", is_shadow) {
                        self.config.visual_mode = if is_shadow {
                            VisualMode::Flat
                        } else {
                            VisualMode::FullShadow
                        };
                        changed = true;
                    }
                    ui.add_space(6.0);
                    if compact_toggle_chip(ui, "100%", self.preview_zoom_100) {
                        self.preview_zoom_100 = true;
                    }
                    if compact_toggle_chip(ui, "Fit", !self.preview_zoom_100) {
                        self.preview_zoom_100 = false;
                    }
                });
            });

            ui.add_space(10.0);

            let stage_h = (ui.available_height()
                - if self.status_error.is_some() {
                    22.0
                } else {
                    0.0
                })
            .max(180.0);
            let stage_w = ui.available_width();

            ui.allocate_ui(egui::vec2(stage_w, stage_h), |ui| {
                if let Some(err) = &self.preview_error {
                    ui.colored_label(DOT_ERR, format!("Render error: {err}"));
                } else if let Some(tex) = &self.preview_texture {
                    if self.preview_zoom_100 {
                        egui::Frame::NONE
                            .fill(BG_TRACK)
                            .stroke(egui::Stroke::new(1.0, BORDER_HAIRLINE))
                            .corner_radius(egui::CornerRadius::same(4))
                            .inner_margin(egui::Margin::same(1))
                            .show(ui, |ui| {
                                egui::ScrollArea::both().show(ui, |ui| {
                                    ui.image((
                                        tex.id(),
                                        egui::vec2(PREVIEW_WIDTH as f32, PREVIEW_HEIGHT as f32),
                                    ));
                                });
                            });
                    } else {
                        let pad = 16.0;
                        let avail_w = (stage_w - pad * 2.0).max(160.0);
                        let avail_h = (stage_h - pad * 2.0).max(90.0);
                        let scale =
                            (avail_w / PREVIEW_WIDTH as f32).min(avail_h / PREVIEW_HEIGHT as f32);
                        let img_size =
                            egui::vec2(PREVIEW_WIDTH as f32 * scale, PREVIEW_HEIGHT as f32 * scale);
                        let (outer_rect, _) = ui.allocate_exact_size(
                            egui::vec2(stage_w, stage_h),
                            egui::Sense::hover(),
                        );
                        let img_rect = egui::Rect::from_center_size(outer_rect.center(), img_size);
                        let painter = ui.painter();

                        // Subtle natural shadow under frameless canvas.
                        painter.rect_filled(
                            img_rect.expand(12.0).translate(egui::vec2(0.0, 8.0)),
                            egui::CornerRadius::same(8),
                            egui::Color32::from_rgba_unmultiplied(0, 0, 0, 60),
                        );
                        painter.rect_filled(
                            img_rect.expand(4.0).translate(egui::vec2(0.0, 3.0)),
                            egui::CornerRadius::same(5),
                            egui::Color32::from_rgba_unmultiplied(0, 0, 0, 85),
                        );
                        painter.image(
                            tex.id(),
                            img_rect,
                            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                            egui::Color32::WHITE,
                        );
                        // Subtle architectural border on top.
                        painter.rect_stroke(
                            img_rect,
                            egui::CornerRadius::same(3),
                            egui::Stroke::new(1.0, egui::Color32::from_rgb(0x28, 0x28, 0x2F)),
                            egui::StrokeKind::Inside,
                        );
                    }
                }
            });

            if let Some(err) = &self.status_error {
                ui.add_space(4.0);
                ui.label(egui::RichText::new(err).size(11.0).color(DOT_ERR));
            }
        });

        changed
    }

    fn render_calibration_canvas(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) -> bool {
        let mut changed = false;
        let ppp = ctx.pixels_per_point().max(0.5);

        ui.vertical(|ui| {
            // Minimal quiet caption bar.
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("1:1 Physical Calibration · ISO/IEC 7810 ID-1")
                        .size(11.5)
                        .color(TEXT_SECONDARY),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        egui::RichText::new(format!("Scale {:.0}% ({ppp:.2} px/pt)", ppp * 100.0))
                            .monospace()
                            .size(10.5)
                            .color(TEXT_MUTED),
                    );
                });
            });

            ui.add_space(10.0);

            let stage_size = ui.available_size();
            let (stage_rect, _) = ui.allocate_exact_size(stage_size, egui::Sense::hover());

            // Subtle dimmed live wallpaper backdrop for spatial context.
            {
                let painter = ui.painter_at(stage_rect);
                painter.rect_filled(stage_rect, egui::CornerRadius::same(4), BG_TRACK);
                if let Some(tex) = &self.preview_texture {
                    let scale = (stage_rect.width() / PREVIEW_WIDTH as f32)
                        .max(stage_rect.height() / PREVIEW_HEIGHT as f32);
                    let draw_size =
                        egui::vec2(PREVIEW_WIDTH as f32 * scale, PREVIEW_HEIGHT as f32 * scale);
                    let bg_rect = egui::Rect::from_center_size(stage_rect.center(), draw_size);
                    painter.image(
                        tex.id(),
                        bg_rect,
                        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                        egui::Color32::from_white_alpha(46),
                    );
                }
                painter.rect_filled(
                    stage_rect,
                    egui::CornerRadius::same(4),
                    egui::Color32::from_rgba_unmultiplied(0x0E, 0x0E, 0x10, 185),
                );
                painter.rect_stroke(
                    stage_rect,
                    egui::CornerRadius::same(4),
                    egui::Stroke::new(1.0, BORDER_HAIRLINE),
                    egui::StrokeKind::Inside,
                );
            }

            // True-scale card dimensions in egui logical points (physical px / pixels_per_point).
            let card_w_pt = (self.card_width_px as f32 / ppp).max(64.0);
            let card_h_pt = card_w_pt * (ISO_ID1_CARD_HEIGHT_MM / ISO_ID1_CARD_WIDTH_MM) as f32;
            let max_draw_w = (stage_rect.width() - 104.0).max(80.0);
            let max_draw_h = (stage_rect.height() - 190.0).max(60.0);
            let card_draw_w = card_w_pt.min(max_draw_w);
            let card_draw_h = card_h_pt.min(max_draw_h);
            let card_clipped = card_w_pt > max_draw_w + 0.5;

            let card_center = egui::pos2(stage_rect.center().x, stage_rect.center().y - 44.0);
            let card_rect =
                egui::Rect::from_center_size(card_center, egui::vec2(card_draw_w, card_draw_h));

            // Draggable right edge handle.
            let handle_rect = egui::Rect::from_center_size(
                egui::pos2(card_rect.max.x, card_rect.center().y),
                egui::vec2(20.0, card_rect.height().max(48.0)),
            );
            let handle_resp = ui.interact(
                handle_rect,
                egui::Id::unique("gridmat_drafting_handle"),
                egui::Sense::click_and_drag(),
            );
            if handle_resp.hovered() || handle_resp.dragged() {
                ctx.set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
            }
            if handle_resp.dragged() {
                let delta_px = handle_resp.drag_delta().x as f64 * ppp as f64 * 2.0;
                self.card_width_px =
                    (self.card_width_px + delta_px).clamp(CARD_WIDTH_MIN_PX, CARD_WIDTH_MAX_PX);
                if self.config.calibration.is_some() {
                    changed = true;
                }
            }

            let painter = ui.painter_at(stage_rect);

            // Swiss architectural drafting outline (zero cartoon credit card artwork).
            let corner_r =
                ((3.18 / ISO_ID1_CARD_WIDTH_MM) * card_draw_w as f64).clamp(4.0, 18.0) as u8;
            painter.rect_filled(
                card_rect,
                egui::CornerRadius::same(corner_r),
                egui::Color32::from_rgba_unmultiplied(0x16, 0x16, 0x1A, 224),
            );

            // Internal precision hairline crosshairs.
            let cross_col = egui::Color32::from_rgba_unmultiplied(0xF2, 0xF2, 0xF4, 34);
            painter.line_segment(
                [
                    egui::pos2(card_rect.center().x, card_rect.min.y),
                    egui::pos2(card_rect.center().x, card_rect.max.y),
                ],
                egui::Stroke::new(1.0, cross_col),
            );
            painter.line_segment(
                [
                    egui::pos2(card_rect.min.x, card_rect.center().y),
                    egui::pos2(card_rect.max.x, card_rect.center().y),
                ],
                egui::Stroke::new(1.0, cross_col),
            );

            // Crisp monochrome ISO border.
            painter.rect_stroke(
                card_rect,
                egui::CornerRadius::same(corner_r),
                egui::Stroke::new(1.5, TEXT_PRIMARY),
                egui::StrokeKind::Inside,
            );

            // Outside corner registration ticks.
            draw_registration_ticks(
                &painter,
                card_rect.expand(6.0),
                10.0,
                egui::Color32::from_rgba_unmultiplied(0xF2, 0xF2, 0xF4, 150),
            );

            // Subtle centered specification readout.
            painter.text(
                egui::pos2(card_rect.center().x, card_rect.center().y - 8.0),
                egui::Align2::CENTER_CENTER,
                "85.60 × 53.98 mm",
                egui::FontId::monospace(12.0),
                TEXT_PRIMARY,
            );
            painter.text(
                egui::pos2(card_rect.center().x, card_rect.center().y + 10.0),
                egui::Align2::CENTER_CENTER,
                format!(
                    "{:.1} × {:.1} px",
                    self.card_width_px,
                    self.card_width_px * (ISO_ID1_CARD_HEIGHT_MM / ISO_ID1_CARD_WIDTH_MM)
                ),
                egui::FontId::monospace(10.5),
                TEXT_SECONDARY,
            );

            // Horizontal dimension line above outline.
            let dim_y = card_rect.min.y - 18.0;
            painter.line_segment(
                [
                    egui::pos2(card_rect.min.x, dim_y),
                    egui::pos2(card_rect.max.x, dim_y),
                ],
                egui::Stroke::new(1.0, TEXT_MUTED),
            );
            painter.line_segment(
                [
                    egui::pos2(card_rect.min.x, dim_y - 4.0),
                    egui::pos2(card_rect.min.x, dim_y + 4.0),
                ],
                egui::Stroke::new(1.0, TEXT_MUTED),
            );
            painter.line_segment(
                [
                    egui::pos2(card_rect.max.x, dim_y - 4.0),
                    egui::pos2(card_rect.max.x, dim_y + 4.0),
                ],
                egui::Stroke::new(1.0, TEXT_MUTED),
            );
            painter.text(
                egui::pos2(card_rect.center().x, dim_y - 10.0),
                egui::Align2::CENTER_CENTER,
                if card_clipped {
                    "85.60 mm (clipped)"
                } else {
                    "85.60 mm"
                },
                egui::FontId::monospace(10.5),
                if card_clipped {
                    DOT_WARN
                } else {
                    TEXT_SECONDARY
                },
            );

            // Vertical dimension line left of outline.
            let dim_x = card_rect.min.x - 18.0;
            painter.line_segment(
                [
                    egui::pos2(dim_x, card_rect.min.y),
                    egui::pos2(dim_x, card_rect.max.y),
                ],
                egui::Stroke::new(1.0, TEXT_MUTED),
            );
            painter.line_segment(
                [
                    egui::pos2(dim_x - 4.0, card_rect.min.y),
                    egui::pos2(dim_x + 4.0, card_rect.min.y),
                ],
                egui::Stroke::new(1.0, TEXT_MUTED),
            );
            painter.line_segment(
                [
                    egui::pos2(dim_x - 4.0, card_rect.max.y),
                    egui::pos2(dim_x + 4.0, card_rect.max.y),
                ],
                egui::Stroke::new(1.0, TEXT_MUTED),
            );
            painter.text(
                egui::pos2(dim_x - 28.0, card_rect.center().y),
                egui::Align2::CENTER_CENTER,
                "53.98\nmm",
                egui::FontId::monospace(9.5),
                TEXT_SECONDARY,
            );

            // Subtle draggable right-edge grip bars.
            let grip_col = if handle_resp.dragged() {
                TEXT_PRIMARY
            } else if handle_resp.hovered() {
                egui::Color32::from_rgb(0xC8, 0xC8, 0xD0)
            } else {
                TEXT_SECONDARY
            };
            let gx = card_rect.max.x;
            let cy = card_rect.center().y;
            for offset in [-2.0_f32, 2.0_f32] {
                painter.line_segment(
                    [
                        egui::pos2(gx + offset, cy - 14.0),
                        egui::pos2(gx + offset, cy + 14.0),
                    ],
                    egui::Stroke::new(1.2, grip_col),
                );
            }

            // Minimal monochrome 0–10 cm / 0–4 in scale bar beneath the outline.
            let px_per_mm_pt = calibration_px_per_mm(self.card_width_px) as f32 / ppp;
            let ruler_top = (card_rect.max.y + 40.0).min(stage_rect.max.y - 84.0);
            draw_precision_scale_bar(&painter, stage_rect, ruler_top, px_per_mm_pt);
        });

        changed
    }
}

impl eframe::App for SettingsApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if self.config.calendar.show_clock {
            let now_secs = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            if now_secs / 60 != self.last_preview_minute {
                self.preview_dirty = true;
            }
            let wait_secs = (60 - (now_secs % 60)).max(1);
            ctx.request_repaint_after(Duration::from_secs(wait_secs));
        }
        self.refresh_preview_if_dirty(&ctx);

        let mut changed = false;
        let mut save_now = false;

        // Keyboard shortcut Ctrl+S / Cmd+S to flush immediately.
        if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::S)) {
            save_now = true;
        }

        egui::Panel::left("gridmat_left_inspector")
            .resizable(true)
            .default_size(340.0)
            .min_size(300.0)
            .max_size(420.0)
            .frame(
                egui::Frame::NONE
                    .fill(BG_INSPECTOR)
                    .stroke(egui::Stroke::new(1.0, BORDER_HAIRLINE))
                    .inner_margin(egui::Margin::symmetric(16, 14)),
            )
            .show(ui, |ui| {
                if self.render_inspector_header(ui) {
                    changed = true;
                }
                ui.add_space(10.0);
                draw_hairline(ui);
                ui.add_space(10.0);

                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| match self.active_tab {
                        InspectorTab::Theme => {
                            changed |= self.render_tab_theme(ui);
                        }
                        InspectorTab::Layout => {
                            changed |= self.render_tab_layout(ui);
                        }
                        InspectorTab::Grid => {
                            changed |= self.render_tab_grid(ui);
                        }
                        InspectorTab::Calibrate => {
                            changed |= self.render_tab_calibrate(ui);
                        }
                    });
            });

        egui::CentralPanel::default()
            .frame(
                egui::Frame::NONE
                    .fill(BG_CANVAS)
                    .inner_margin(egui::Margin::symmetric(20, 14)),
            )
            .show(ui, |ui| match self.active_tab {
                InspectorTab::Calibrate => {
                    changed |= self.render_calibration_canvas(ui, &ctx);
                }
                _ => {
                    changed |= self.render_preview_canvas(ui);
                }
            });

        // On non-Windows platforms without native Win32 UpdateLayeredWindow glass HUD,
        // keep a subtle in-window live update confirmation.
        #[cfg(not(target_os = "windows"))]
        if let Some(until) = self.hud_until {
            if Instant::now() < until {
                egui::Area::new(egui::Id::unique("gridmat_center_glass_hud"))
                    .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                    .interactable(false)
                    .show(&ctx, |ui| {
                        egui::Frame::NONE
                            .fill(egui::Color32::from_rgba_unmultiplied(20, 20, 24, 218))
                            .stroke(egui::Stroke::new(1.0, BORDER_ACTIVE))
                            .corner_radius(egui::CornerRadius::same(10))
                            .inner_margin(egui::Margin::symmetric(18, 11))
                            .show(ui, |ui| {
                                ui.label(
                                    egui::RichText::new("Applied")
                                        .size(12.5)
                                        .strong()
                                        .color(TEXT_PRIMARY),
                                );
                            });
                    });
                ctx.request_repaint_after(Duration::from_millis(60));
            } else {
                self.hud_until = None;
            }
        }

        if save_now {
            self.last_edit_at = None;
            self.preview_dirty = true;
            self.save_config();
            ctx.request_repaint();
        } else if changed {
            self.preview_dirty = true;
            let now = Instant::now();
            self.last_edit_at = Some(now);
            #[cfg(not(target_os = "windows"))]
            {
                self.hud_until = Some(now + Duration::from_millis(1600));
            }
            ctx.request_repaint_after(Duration::from_millis(60));
        }

        if let Some(edited) = self.last_edit_at {
            if edited.elapsed() >= Duration::from_millis(250) {
                self.last_edit_at = None;
                self.save_config();
            } else {
                ctx.request_repaint_after(Duration::from_millis(60));
            }
        }

        if let Some(flash_until) = self.sync_flash_until {
            if Instant::now() >= flash_until {
                self.sync_flash_until = None;
            } else {
                ctx.request_repaint_after(Duration::from_millis(120));
            }
        }
    }
}

// ============================================================================
// Minimal Swiss Control Helpers
// ============================================================================

fn section_heading(ui: &mut egui::Ui, title: &str) {
    ui.label(
        egui::RichText::new(title)
            .size(11.5)
            .strong()
            .color(TEXT_SECONDARY),
    );
    ui.add_space(4.0);
}

fn section_heading_inline(ui: &mut egui::Ui, title: &str) {
    ui.label(
        egui::RichText::new(title)
            .size(11.5)
            .strong()
            .color(TEXT_SECONDARY),
    );
}

fn section_divider(ui: &mut egui::Ui) {
    ui.add_space(12.0);
    draw_hairline(ui);
    ui.add_space(12.0);
}

fn draw_hairline(ui: &mut egui::Ui) {
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), egui::Sense::hover());
    ui.painter()
        .rect_filled(rect, egui::CornerRadius::ZERO, BORDER_HAIRLINE);
}

fn link_button(ui: &mut egui::Ui, label: &str) -> bool {
    let resp = ui.add(
        egui::Button::new(egui::RichText::new(label).size(11.5).color(TEXT_SECONDARY)).frame(false),
    );
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.clicked()
}

fn property_row(ui: &mut egui::Ui, label: &str, add_control: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(label).size(12.0).color(TEXT_SECONDARY));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            add_control(ui);
        });
    });
}

fn property_toggle_row(ui: &mut egui::Ui, label: &str, value: &mut bool) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(label).size(12.0).color(TEXT_PRIMARY));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            changed = neutral_toggle_switch(ui, value).changed();
        });
    });
    changed
}

fn kv_row(ui: &mut egui::Ui, label: &str, value: &str) {
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(label).size(11.5).color(TEXT_SECONDARY));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                egui::RichText::new(value)
                    .monospace()
                    .size(11.0)
                    .color(TEXT_PRIMARY),
            );
        });
    });
}

fn neutral_toggle_switch(ui: &mut egui::Ui, value: &mut bool) -> egui::Response {
    let desired = egui::vec2(30.0, 17.0);
    let (rect, mut response) = ui.allocate_exact_size(desired, egui::Sense::click());
    if response.clicked() {
        *value = !*value;
        response.mark_changed();
    }
    let t = ui.ctx().animate_bool(response.id, *value);
    let track = lerp_color(
        BG_CONTROL_HOVER,
        egui::Color32::from_rgb(0x6B, 0x6B, 0x76),
        t,
    );
    let p = ui.painter();
    p.rect_filled(rect, egui::CornerRadius::same(9), track);
    p.rect_stroke(
        rect,
        egui::CornerRadius::same(9),
        egui::Stroke::new(
            1.0,
            if *value {
                TEXT_SECONDARY
            } else {
                BORDER_CONTROL
            },
        ),
        egui::StrokeKind::Inside,
    );
    let cx = egui::lerp((rect.min.x + 8.5)..=(rect.max.x - 8.5), t);
    let knob = if *value { TEXT_PRIMARY } else { TEXT_SECONDARY };
    p.circle_filled(egui::pos2(cx, rect.center().y), 5.5, knob);
    response
}

fn segmented_control<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    id_salt: &str,
    current: &mut T,
    options: &[(T, &str)],
) -> bool {
    let mut changed = false;
    let total_w = ui.available_width();
    let count = options.len().max(1) as f32;
    let pad = 2.0;
    let gap = 2.0;
    let seg_w = ((total_w - pad * 2.0 - gap * (count - 1.0)) / count).max(34.0);

    egui::Frame::NONE
        .fill(BG_TRACK)
        .stroke(egui::Stroke::new(1.0, BORDER_HAIRLINE))
        .corner_radius(egui::CornerRadius::same(6))
        .inner_margin(egui::Margin::same(2))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for (idx, (val, label)) in options.iter().enumerate() {
                    let selected = *current == *val;
                    let (rect, resp) =
                        ui.allocate_exact_size(egui::vec2(seg_w, 24.0), egui::Sense::click());
                    let t = ui
                        .ctx()
                        .animate_bool(egui::Id::unique((id_salt, idx)), selected);
                    let fill = if selected {
                        lerp_color(BG_CONTROL_HOVER, BG_CONTROL_ACTIVE, t)
                    } else if resp.hovered() {
                        BG_CONTROL
                    } else {
                        egui::Color32::TRANSPARENT
                    };
                    let p = ui.painter();
                    p.rect_filled(rect, egui::CornerRadius::same(4), fill);
                    if selected {
                        p.rect_stroke(
                            rect,
                            egui::CornerRadius::same(4),
                            egui::Stroke::new(1.0, BORDER_ACTIVE),
                            egui::StrokeKind::Inside,
                        );
                    }
                    p.text(
                        rect.center(),
                        egui::Align2::CENTER_CENTER,
                        *label,
                        egui::FontId::proportional(11.5),
                        if selected || resp.hovered() {
                            TEXT_PRIMARY
                        } else {
                            TEXT_SECONDARY
                        },
                    );
                    if resp.clicked() && !selected {
                        *current = *val;
                        changed = true;
                    }
                }
            });
        });
    changed
}

fn compact_option_button(ui: &mut egui::Ui, width: f32, label: &str, selected: bool) -> bool {
    ui.add_sized(
        [width, 26.0],
        egui::Button::new(egui::RichText::new(label).size(11.5).color(if selected {
            TEXT_PRIMARY
        } else {
            TEXT_SECONDARY
        }))
        .fill(if selected {
            BG_CONTROL_ACTIVE
        } else {
            BG_CONTROL
        })
        .stroke(egui::Stroke::new(
            1.0,
            if selected {
                BORDER_ACTIVE
            } else {
                BORDER_CONTROL
            },
        ))
        .corner_radius(egui::CornerRadius::same(5)),
    )
    .clicked()
}

fn compact_toggle_chip(ui: &mut egui::Ui, label: &str, active: bool) -> bool {
    ui.add(
        egui::Button::new(egui::RichText::new(label).size(11.0).color(if active {
            TEXT_PRIMARY
        } else {
            TEXT_SECONDARY
        }))
        .fill(if active { BG_CONTROL_ACTIVE } else { BG_TRACK })
        .stroke(egui::Stroke::new(
            1.0,
            if active {
                BORDER_ACTIVE
            } else {
                BORDER_HAIRLINE
            },
        ))
        .corner_radius(egui::CornerRadius::same(5))
        .min_size(egui::vec2(56.0, 24.0)),
    )
    .clicked()
}

fn slider_row(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    readout: String,
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.add_sized(
            [72.0, 20.0],
            egui::Label::new(egui::RichText::new(label).size(12.0).color(TEXT_SECONDARY)),
        );
        let slider_w = (ui.available_width() - 62.0).max(80.0);
        ui.spacing_mut().slider_width = slider_w;
        changed |= ui
            .add(egui::Slider::new(value, range).show_value(false))
            .changed();
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                egui::RichText::new(readout)
                    .monospace()
                    .size(10.5)
                    .color(TEXT_PRIMARY),
            );
        });
    });
    changed
}

fn preset_list_row(ui: &mut egui::Ui, preset: &ShowcasePreset, selected: bool) -> bool {
    let width = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 32.0), egui::Sense::click());
    let fill = if selected {
        BG_CONTROL_ACTIVE
    } else if resp.hovered() {
        BG_CONTROL_HOVER
    } else {
        egui::Color32::TRANSPARENT
    };
    let p = ui.painter();
    p.rect_filled(rect, egui::CornerRadius::same(6), fill);
    if selected {
        p.rect_stroke(
            rect,
            egui::CornerRadius::same(6),
            egui::Stroke::new(1.0, BORDER_ACTIVE),
            egui::StrokeKind::Inside,
        );
    }

    // Pure solid color chip (no slider lines, no icons).
    let resolved = resolve_palette(&curated_palette_from_index(preset.pal_idx)).ok();
    let surface_c = resolved.map_or(BG_CONTROL, |r| rgba_to_c32(r.surface));
    let chip = egui::Rect::from_min_size(
        egui::pos2(rect.min.x + 8.0, rect.center().y - 7.5),
        egui::vec2(15.0, 15.0),
    );
    p.rect_filled(chip, egui::CornerRadius::same(4), surface_c);
    p.rect_stroke(
        chip,
        egui::CornerRadius::same(4),
        egui::Stroke::new(
            1.0,
            egui::Color32::from_rgba_unmultiplied(255, 255, 255, 56),
        ),
        egui::StrokeKind::Inside,
    );
    if let Some(dot) = CURATED_SWATCHES[preset.pal_idx].accent_dot {
        p.circle_filled(egui::pos2(chip.max.x - 4.0, chip.min.y + 4.0), 2.5, dot);
    }

    p.text(
        egui::pos2(chip.max.x + 10.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        preset.title,
        egui::FontId::proportional(12.0),
        if selected {
            TEXT_PRIMARY
        } else {
            egui::Color32::from_rgb(0xD8, 0xD8, 0xDE)
        },
    );
    p.text(
        egui::pos2(rect.max.x - 9.0, rect.center().y),
        egui::Align2::RIGHT_CENTER,
        preset.tag,
        egui::FontId::monospace(10.0),
        if selected { TEXT_SECONDARY } else { TEXT_MUTED },
    );

    resp.clicked()
}

fn palette_swatch_grid(
    ui: &mut egui::Ui,
    allow_curated: bool,
    selected_idx: usize,
) -> Option<usize> {
    let mut clicked = None;
    let gap = 6.0;
    let tile_w = ((ui.available_width() - gap * 2.0) / 3.0).max(78.0);
    let tile_h = 40.0;

    egui::Grid::new("palette_solid_3x3")
        .num_columns(3)
        .spacing([gap, gap])
        .show(ui, |ui| {
            for (idx, meta) in CURATED_SWATCHES.iter().enumerate() {
                let selected = allow_curated && selected_idx == idx;
                let (rect, resp) =
                    ui.allocate_exact_size(egui::vec2(tile_w, tile_h), egui::Sense::click());
                let resolved = resolve_palette(&curated_palette_from_index(idx)).ok();
                let surface_c = resolved.map_or(BG_CONTROL, |r| rgba_to_c32(r.surface));

                let p = ui.painter();
                p.rect_filled(
                    rect,
                    egui::CornerRadius::same(6),
                    if selected {
                        BG_CONTROL_ACTIVE
                    } else if resp.hovered() {
                        BG_CONTROL_HOVER
                    } else {
                        BG_CONTROL
                    },
                );
                p.rect_stroke(
                    rect,
                    egui::CornerRadius::same(6),
                    egui::Stroke::new(
                        if selected { 1.4 } else { 1.0 },
                        if selected {
                            TEXT_PRIMARY
                        } else if resp.hovered() {
                            BORDER_ACTIVE
                        } else {
                            BORDER_CONTROL
                        },
                    ),
                    egui::StrokeKind::Inside,
                );

                // Clean solid square color swatch.
                let chip = egui::Rect::from_min_size(
                    egui::pos2(rect.min.x + 8.0, rect.center().y - 9.0),
                    egui::vec2(18.0, 18.0),
                );
                p.rect_filled(chip, egui::CornerRadius::same(4), surface_c);
                p.rect_stroke(
                    chip,
                    egui::CornerRadius::same(4),
                    egui::Stroke::new(
                        1.0,
                        egui::Color32::from_rgba_unmultiplied(255, 255, 255, 58),
                    ),
                    egui::StrokeKind::Inside,
                );
                if let Some(dot) = meta.accent_dot {
                    p.circle_filled(egui::pos2(chip.max.x - 4.5, chip.min.y + 4.5), 2.8, dot);
                }

                p.text(
                    egui::pos2(chip.max.x + 7.0, rect.center().y),
                    egui::Align2::LEFT_CENTER,
                    meta.short_name,
                    egui::FontId::proportional(10.5),
                    if selected {
                        TEXT_PRIMARY
                    } else {
                        TEXT_SECONDARY
                    },
                );

                if resp.clicked() {
                    clicked = Some(idx);
                }
                if resp.hovered() {
                    let _ = resp.clone().on_hover_text(meta.hex);
                }
                if idx % 3 == 2 {
                    ui.end_row();
                }
            }
        });

    clicked
}

fn hex_input_row(ui: &mut egui::Ui, label: &str, value: &mut String) -> bool {
    let mut changed = false;
    let parsed = parse_hex_color(value).ok();
    ui.horizontal(|ui| {
        let chip_col = parsed
            .map(rgba_to_c32)
            .unwrap_or_else(|| egui::Color32::from_rgb(0x40, 0x1A, 0x1A));
        let (chip, _) = ui.allocate_exact_size(egui::vec2(16.0, 16.0), egui::Sense::hover());
        ui.painter()
            .rect_filled(chip, egui::CornerRadius::same(4), chip_col);
        ui.painter().rect_stroke(
            chip,
            egui::CornerRadius::same(4),
            egui::Stroke::new(
                1.0,
                if parsed.is_some() {
                    BORDER_ACTIVE
                } else {
                    DOT_ERR
                },
            ),
            egui::StrokeKind::Inside,
        );
        ui.label(egui::RichText::new(label).size(11.5).color(TEXT_SECONDARY));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            changed |= ui
                .add(
                    egui::TextEdit::singleline(value)
                        .font(egui::FontId::monospace(11.5))
                        .desired_width(104.0),
                )
                .changed();
        });
    });
    changed
}

fn draw_registration_ticks(
    painter: &egui::Painter,
    rect: egui::Rect,
    arm: f32,
    color: egui::Color32,
) {
    let s = egui::Stroke::new(1.0, color);
    painter.line_segment(
        [rect.left_top(), egui::pos2(rect.min.x + arm, rect.min.y)],
        s,
    );
    painter.line_segment(
        [rect.left_top(), egui::pos2(rect.min.x, rect.min.y + arm)],
        s,
    );
    painter.line_segment(
        [rect.right_top(), egui::pos2(rect.max.x - arm, rect.min.y)],
        s,
    );
    painter.line_segment(
        [rect.right_top(), egui::pos2(rect.max.x, rect.min.y + arm)],
        s,
    );
    painter.line_segment(
        [rect.left_bottom(), egui::pos2(rect.min.x + arm, rect.max.y)],
        s,
    );
    painter.line_segment(
        [rect.left_bottom(), egui::pos2(rect.min.x, rect.max.y - arm)],
        s,
    );
    painter.line_segment(
        [
            rect.right_bottom(),
            egui::pos2(rect.max.x - arm, rect.max.y),
        ],
        s,
    );
    painter.line_segment(
        [
            rect.right_bottom(),
            egui::pos2(rect.max.x, rect.max.y - arm),
        ],
        s,
    );
}

fn draw_precision_scale_bar(
    painter: &egui::Painter,
    stage_rect: egui::Rect,
    ruler_top: f32,
    px_per_mm_pt: f32,
) {
    let full_mm = 100.0_f32;
    let max_w = (stage_rect.width() - 80.0).max(160.0);
    let draw_w = (full_mm * px_per_mm_pt).min(max_w);
    let visible_mm = (draw_w / px_per_mm_pt.max(0.1)).floor() as i32;
    let start_x = stage_rect.center().x - draw_w * 0.5;
    let mid_y = ruler_top + 28.0;

    // Metric top ticks.
    for mm in 0..=visible_mm {
        let x = start_x + mm as f32 * px_per_mm_pt;
        let (h, col) = if mm % 10 == 0 {
            (13.0, TEXT_PRIMARY)
        } else if mm % 5 == 0 {
            (8.5, TEXT_SECONDARY)
        } else {
            (4.5, TEXT_MUTED)
        };
        painter.line_segment(
            [egui::pos2(x, mid_y - h), egui::pos2(x, mid_y)],
            egui::Stroke::new(if mm % 10 == 0 { 1.2 } else { 1.0 }, col),
        );
        if mm % 10 == 0 {
            let label = if mm == 0 {
                "0 cm".to_string()
            } else {
                format!("{}", mm / 10)
            };
            painter.text(
                egui::pos2(x, mid_y - 21.0),
                egui::Align2::CENTER_CENTER,
                label,
                egui::FontId::monospace(9.5),
                TEXT_SECONDARY,
            );
        }
    }

    // Precision spine.
    painter.line_segment(
        [
            egui::pos2(start_x, mid_y),
            egui::pos2(start_x + draw_w, mid_y),
        ],
        egui::Stroke::new(1.0, TEXT_SECONDARY),
    );

    // Imperial bottom ticks.
    let px_per_in_pt = px_per_mm_pt * MM_PER_INCH as f32;
    let max_eighths = ((draw_w / px_per_in_pt.max(1.0)) * 8.0).floor() as i32;
    for e in 0..=max_eighths {
        let x = start_x + (e as f32 / 8.0) * px_per_in_pt;
        let (h, col) = if e % 8 == 0 {
            (12.0, TEXT_SECONDARY)
        } else if e % 4 == 0 {
            (8.0, TEXT_MUTED)
        } else {
            (4.5, egui::Color32::from_rgb(0x45, 0x45, 0x4E))
        };
        painter.line_segment(
            [egui::pos2(x, mid_y), egui::pos2(x, mid_y + h)],
            egui::Stroke::new(1.0, col),
        );
        if e % 8 == 0 {
            let label = if e == 0 {
                "0 in".to_string()
            } else {
                format!("{}", e / 8)
            };
            painter.text(
                egui::pos2(x, mid_y + 20.0),
                egui::Align2::CENTER_CENTER,
                label,
                egui::FontId::monospace(9.5),
                TEXT_MUTED,
            );
        }
    }
}

// ============================================================================
// Pure Helper Functions (Unit-Tested)
// ============================================================================

fn calibration_px_per_mm(card_width_px: f64) -> f64 {
    card_width_px / ISO_ID1_CARD_WIDTH_MM
}

fn active_preset_index(
    config: &MatConfig,
    use_custom_palette: bool,
    selected_curated: usize,
) -> Option<usize> {
    if use_custom_palette || config.theme_mode == ThemeMode::AutoOs {
        return None;
    }
    SHOWCASE_PRESETS.iter().position(|p| {
        config.app_mode == p.app_mode
            && config.calendar.style == p.cal_style
            && config.calendar.show_today_highlight == p.today
            && config.visual_mode == p.vis_mode
            && config.shadow_profile == p.sh_prof
            && selected_curated == p.pal_idx
    })
}

fn calendar_style_display(style: CalendarStyle) -> &'static str {
    match style {
        CalendarStyle::Auto => "Auto Adaptive",
        CalendarStyle::Style1GeometricCrop => "Style 1 · Crop",
        CalendarStyle::Style2EditorialRuled => "Style 2 · Ruled",
        CalendarStyle::PortraitMobile => "Portrait Mobile",
        CalendarStyle::FoldableTablet => "Foldable / Tablet",
    }
}

fn mode_style_caption(config: &MatConfig) -> String {
    match config.app_mode {
        AppMode::CuttingMat => "Cutting Mat".to_string(),
        AppMode::SwissCalendar => format!(
            "Swiss Calendar · {}",
            calendar_style_display(config.calendar.style)
        ),
        AppMode::Hybrid => format!("Hybrid · {}", calendar_style_display(config.calendar.style)),
    }
}

fn format_utc_offset(minutes: i32) -> String {
    let sign = if minutes >= 0 { '+' } else { '-' };
    let abs = minutes.unsigned_abs();
    format!("UTC{sign}{:02}:{:02}", abs / 60, abs % 60)
}

fn rgba_to_c32(c: RgbaColor) -> egui::Color32 {
    egui::Color32::from_rgba_unmultiplied(c.r, c.g, c.b, c.a)
}

fn lerp_color(a: egui::Color32, b: egui::Color32, t: f32) -> egui::Color32 {
    let t = t.clamp(0.0, 1.0);
    let inv = 1.0 - t;
    egui::Color32::from_rgba_unmultiplied(
        (a.r() as f32 * inv + b.r() as f32 * t).round() as u8,
        (a.g() as f32 * inv + b.g() as f32 * t).round() as u8,
        (a.b() as f32 * inv + b.b() as f32 * t).round() as u8,
        (a.a() as f32 * inv + b.a() as f32 * t).round() as u8,
    )
}

fn curated_palette_from_index(idx: usize) -> PaletteId {
    match idx {
        1 => PaletteId::MatteCharcoal,
        2 => PaletteId::WarmStudioCream,
        3 => PaletteId::DraftingSlateBlue,
        4 => PaletteId::TerracottaClay,
        5 => PaletteId::SwissVermilion,
        6 => PaletteId::SwissForestGreen,
        7 => PaletteId::SwissObsidianAccent,
        8 => PaletteId::SwissOledBlack,
        _ => PaletteId::ClassicCraftGreen,
    }
}

fn index_from_curated_palette(palette: &PaletteId) -> usize {
    match palette {
        PaletteId::MatteCharcoal => 1,
        PaletteId::WarmStudioCream => 2,
        PaletteId::DraftingSlateBlue => 3,
        PaletteId::TerracottaClay => 4,
        PaletteId::SwissVermilion => 5,
        PaletteId::SwissForestGreen => 6,
        PaletteId::SwissObsidianAccent => 7,
        PaletteId::SwissOledBlack => 8,
        _ => 0,
    }
}

fn default_custom_palette() -> CustomPalette {
    CustomPalette {
        surface: "#1C362D".to_string(),
        minor: "#2D5245".to_string(),
        major: "#598B77".to_string(),
        border: "#9BC7B5".to_string(),
        guide: "#D9B96A".to_string(),
        text: "#DCEAE3".to_string(),
        shadow_tint: Some("#0A1410".to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn active_preset_matches_all_showcase_presets_and_rejects_custom() {
        for (idx, preset) in SHOWCASE_PRESETS.iter().enumerate() {
            let mut cfg = MatConfig {
                app_mode: preset.app_mode,
                visual_mode: preset.vis_mode,
                shadow_profile: preset.sh_prof,
                theme_mode: ThemeMode::Dark,
                ..Default::default()
            };
            cfg.calendar.style = preset.cal_style;
            cfg.calendar.show_today_highlight = preset.today;
            assert_eq!(active_preset_index(&cfg, false, preset.pal_idx), Some(idx));
            assert_eq!(active_preset_index(&cfg, true, preset.pal_idx), None);
        }

        let customized = MatConfig {
            theme_mode: ThemeMode::AutoOs,
            ..Default::default()
        };
        assert_eq!(active_preset_index(&customized, false, 0), None);
    }

    #[test]
    fn all_curated_swatches_resolve_cleanly_and_have_valid_hex() {
        for (idx, meta) in CURATED_SWATCHES.iter().enumerate() {
            let id = curated_palette_from_index(idx);
            assert!(resolve_palette(&id).is_ok(), "palette {idx} failed");
            assert!(
                parse_hex_color(meta.hex).is_ok(),
                "invalid hex {} on swatch {idx}",
                meta.hex
            );
        }
    }

    #[test]
    fn calibration_math_and_utc_formatting_are_accurate() {
        let card_px = ISO_ID1_CARD_WIDTH_MM / MM_PER_INCH * 96.0;
        let px_per_mm = calibration_px_per_mm(card_px);
        assert!((px_per_mm - 96.0 / MM_PER_INCH).abs() < 1e-6);
        let ppi = compute_credit_card_ppi(card_px).expect("96 PPI is valid");
        assert!((ppi - 96.0).abs() < 1e-4);

        assert!(compute_credit_card_ppi(CARD_WIDTH_MIN_PX).is_ok());
        assert!(compute_credit_card_ppi(CARD_WIDTH_MAX_PX).is_ok());
        assert!(compute_credit_card_ppi(50.0).is_err());

        assert_eq!(format_utc_offset(0), "UTC+00:00");
        assert_eq!(format_utc_offset(360), "UTC+06:00");
        assert_eq!(format_utc_offset(-240), "UTC-04:00");
        assert_eq!(format_utc_offset(330), "UTC+05:30");
    }
}
