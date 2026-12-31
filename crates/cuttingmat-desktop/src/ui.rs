//! On-demand lightweight native `eframe` (`glow`) settings configurator window.
//!
//! Runs strictly in a separate `--settings` child process so the resident tray daemon
//! never loads OpenGL, EGL, GLX, or Mesa drivers.

use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use cuttingmat_core::{
    compute_credit_card_ppi, render, render_glass_hud_rgba, AlignmentMode, AppMode, CalendarStyle,
    CalibrationProfile, CustomPalette, DisplayGeometry, GlassHudInfo, GridVariant, MatConfig,
    MeasurementSystem, PaletteId, PaperGuide, RulerPlacement, RuntimeState, ShadowProfile,
    ThemeMode, VisualMode, WeekendRule, YearProgressMode, ISO_ID1_CARD_HEIGHT_MM,
    ISO_ID1_CARD_WIDTH_MM,
};
use eframe::egui;

use crate::cache::{load_or_init_desktop_config, resolve_private_config_path, save_config_atomic};
use crate::telemetry::redact_pii;

const PREVIEW_WIDTH: u32 = 1280;
const PREVIEW_HEIGHT: u32 = 720;

struct ShowcasePreset {
    label: &'static str,
    rgb: [u8; 3],
    app_mode: AppMode,
    cal_style: CalendarStyle,
    pal_idx: usize,
    vis_mode: VisualMode,
    sh_prof: ShadowProfile,
    today: bool,
}

const SHOWCASE_PRESETS: [ShowcasePreset; 5] = [
    ShowcasePreset {
        label: "Swiss Vermilion · Style 1 (Hero)",
        rgb: [0xD9, 0x42, 0x26],
        app_mode: AppMode::SwissCalendar,
        cal_style: CalendarStyle::Style1GeometricCrop,
        pal_idx: 5,
        vis_mode: VisualMode::FullShadow,
        sh_prof: ShadowProfile::DiagonalDappled,
        today: true,
    },
    ShowcasePreset {
        label: "Swiss Obsidian · Style 2",
        rgb: [0x11, 0x12, 0x14],
        app_mode: AppMode::SwissCalendar,
        cal_style: CalendarStyle::Style2EditorialRuled,
        pal_idx: 7,
        vis_mode: VisualMode::FullShadow,
        sh_prof: ShadowProfile::DiagonalDappled,
        today: true,
    },
    ShowcasePreset {
        label: "Hybrid · Pure OLED Black",
        rgb: [0x00, 0x00, 0x00],
        app_mode: AppMode::Hybrid,
        cal_style: CalendarStyle::Style2EditorialRuled,
        pal_idx: 8,
        vis_mode: VisualMode::Flat,
        sh_prof: ShadowProfile::WindowBlinds,
        today: true,
    },
    ShowcasePreset {
        label: "Swiss Forest · Dappled",
        rgb: [0x1F, 0x3B, 0x2C],
        app_mode: AppMode::SwissCalendar,
        cal_style: CalendarStyle::Auto,
        pal_idx: 6,
        vis_mode: VisualMode::FullShadow,
        sh_prof: ShadowProfile::DiagonalDappled,
        today: true,
    },
    ShowcasePreset {
        label: "Classic Craft Green · Mat",
        rgb: [0x1F, 0x4A, 0x3C],
        app_mode: AppMode::CuttingMat,
        cal_style: CalendarStyle::Auto,
        pal_idx: 0,
        vis_mode: VisualMode::FullShadow,
        sh_prof: ShadowProfile::WindowBlinds,
        today: false,
    },
];

const CURATED_SWATCHES: [(&str, &str, [u8; 3]); 9] = [
    ("Classic Craft Green", "#1F4A3C", [0x1F, 0x4A, 0x3C]),
    ("Matte Charcoal", "#181A1C", [0x18, 0x1A, 0x1C]),
    ("Warm Studio Cream", "#EAE5DC", [0xEA, 0xE5, 0xDC]),
    ("Drafting Slate Blue", "#1E2D3B", [0x1E, 0x2D, 0x3B]),
    ("Terracotta Clay", "#6E3B30", [0x6E, 0x3B, 0x30]),
    ("Swiss Vermilion", "#D94226", [0xD9, 0x42, 0x26]),
    ("Swiss Forest Green", "#1F3B2C", [0x1F, 0x3B, 0x2C]),
    ("Obsidian + Vermilion", "#111214", [0x11, 0x12, 0x14]),
    ("Pure OLED Black", "#000000", [0x00, 0x00, 0x00]),
];

const ALL_PAPER_GUIDES: [(PaperGuide, &str); 6] = [
    (PaperGuide::A4, "A4"),
    (PaperGuide::A5, "A5"),
    (PaperGuide::A6, "A6"),
    (PaperGuide::UsLetter, "US Letter"),
    (PaperGuide::Frame16x9, "16:9 Frame"),
    (PaperGuide::Frame4x3, "4:3 Frame"),
];

/// Launches the standalone `eframe` settings configurator window.
pub fn run_settings_ui() -> Result<(), String> {
    let config_path = resolve_private_config_path().map_err(|e| e.to_string())?;
    let (config, warning) = load_or_init_desktop_config(&config_path);

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("GridMat — Settings & Calibration")
            .with_inner_size([1120.0, 740.0])
            .with_min_inner_size([860.0, 560.0]),
        ..Default::default()
    };

    eframe::run_native(
        "GridMat Settings",
        options,
        Box::new(move |_cc| Ok(Box::new(SettingsApp::new(config, config_path, warning)))),
    )
    .map_err(|e| format!("settings window failed: {e}"))
}

/// Launches a centered frameless transparent glassmorphism popup that auto-closes after 1.9 s.
pub fn run_glass_hud_popup() -> Result<(), String> {
    let config_path = resolve_private_config_path().map_err(|e| e.to_string())?;
    let (mut config, _) = load_or_init_desktop_config(&config_path);
    if config.calendar.auto_tz {
        config.calendar.tz_offset_minutes = crate::platform::query_local_tz_offset_minutes();
    }
    let now_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let runtime = RuntimeState {
        os_dark_mode: crate::platform::query_os_dark_mode(),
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
    preview_dirty: bool,
    preview_texture: Option<egui::TextureHandle>,
    preview_error: Option<String>,
    use_custom_palette: bool,
    selected_curated: usize,
    custom_palette: CustomPalette,
    custom_shadow_hex: String,
    corner_stamp_buf: String,
    paper_flags: [bool; 6],
    card_width_px: f64,
    show_calibration_box: bool,
    status_message: Option<String>,
    last_edit_at: Option<Instant>,
    hud_until: Option<Instant>,
}

impl SettingsApp {
    fn new(config: MatConfig, config_path: PathBuf, warning: Option<String>) -> Self {
        let clamped = config.clamped();
        let os_dark = crate::platform::query_os_dark_mode();
        let active = clamped.active_palette(os_dark);
        let (use_custom_palette, selected_curated, custom_palette) = match active {
            PaletteId::ClassicCraftGreen => (false, 0, default_custom_palette()),
            PaletteId::MatteCharcoal => (false, 1, default_custom_palette()),
            PaletteId::WarmStudioCream => (false, 2, default_custom_palette()),
            PaletteId::DraftingSlateBlue => (false, 3, default_custom_palette()),
            PaletteId::TerracottaClay => (false, 4, default_custom_palette()),
            PaletteId::SwissVermilion => (false, 5, default_custom_palette()),
            PaletteId::SwissForestGreen => (false, 6, default_custom_palette()),
            PaletteId::SwissObsidianAccent => (false, 7, default_custom_palette()),
            PaletteId::SwissOledBlack => (false, 8, default_custom_palette()),
            PaletteId::Custom(c) => (true, 0, c.clone()),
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
        let card_width_px = clamped
            .calibration
            .map(|c| c.credit_card_width_px)
            .unwrap_or(323.5);

        crate::platform::notify_daemon_config_reload();

        Self {
            config: clamped,
            config_path,
            preview_dirty: true,
            preview_texture: None,
            preview_error: None,
            use_custom_palette,
            selected_curated,
            custom_palette,
            custom_shadow_hex,
            corner_stamp_buf,
            paper_flags,
            card_width_px,
            show_calibration_box: false,
            status_message: warning.map(|w| redact_pii(&w)),
            last_edit_at: None,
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

        if self.show_calibration_box {
            self.config.calibration = Some(CalibrationProfile {
                credit_card_width_px: self.card_width_px,
            });
        }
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
        let runtime = RuntimeState {
            os_dark_mode: crate::platform::query_os_dark_mode(),
            timestamp_secs: now_secs,
            reduced_motion: false,
            low_power_mode: false,
        };

        let mut preview_cfg = self.config.clone();
        if preview_cfg.calendar.auto_tz {
            preview_cfg.calendar.tz_offset_minutes =
                crate::platform::query_local_tz_offset_minutes();
        }

        match render(&display, &preview_cfg, &runtime) {
            Ok(out) => {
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
                crate::platform::notify_daemon_config_reload();
                self.status_message = Some("Saved & applied (0 old versions kept).".to_string());
            }
            Err(err) => {
                self.status_message = Some(format!(
                    "Failed to save config: {}",
                    redact_pii(&err.to_string())
                ));
            }
        }
    }
}

impl eframe::App for SettingsApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.refresh_preview_if_dirty(&ctx);

        let mut changed = false;

        egui::Panel::left("gridmat_controls")
            .resizable(true)
            .default_size(350.0)
            .min_size(290.0)
            .max_size(460.0)
            .show(ui, |ui| {
                ui.heading("GridMat Configurator");
                ui.separator();

                egui::ScrollArea::vertical().show(ui, |ui| {
                    // 1-Click README Showcase Presets
                    ui.label(egui::RichText::new("README Showcase Presets").strong());
                    ui.add_space(4.0);
                    for preset in &SHOWCASE_PRESETS {
                        ui.horizontal(|ui| {
                            let (swatch_rect, _) = ui
                                .allocate_exact_size(egui::vec2(16.0, 16.0), egui::Sense::hover());
                            ui.painter().rect_filled(
                                swatch_rect,
                                egui::CornerRadius::same(4),
                                egui::Color32::from_rgb(
                                    preset.rgb[0],
                                    preset.rgb[1],
                                    preset.rgb[2],
                                ),
                            );
                            ui.painter().rect_stroke(
                                swatch_rect,
                                egui::CornerRadius::same(4),
                                egui::Stroke::new(1.0, egui::Color32::from_gray(130)),
                                egui::StrokeKind::Inside,
                            );
                            if ui.button(preset.label).clicked() {
                                self.config.app_mode = preset.app_mode;
                                self.config.calendar.style = preset.cal_style;
                                self.config.calendar.show_today_highlight = preset.today;
                                self.config.visual_mode = preset.vis_mode;
                                self.config.shadow_profile = preset.sh_prof;
                                self.config.theme_mode = ThemeMode::Dark;
                                self.use_custom_palette = false;
                                self.selected_curated = preset.pal_idx;
                                changed = true;
                            }
                        });
                    }
                    ui.separator();

                    // Color Palette (always open with visual swatches)
                    egui::CollapsingHeader::new("Color Palette")
                        .default_open(true)
                        .show(ui, |ui| {
                            let active_dark = crate::platform::query_os_dark_mode();
                            let active_label =
                                format!("{:?}", self.config.active_palette(active_dark));
                            ui.small(format!("Active: {active_label}"));
                            for (idx, (name, hex, rgb)) in CURATED_SWATCHES.iter().enumerate() {
                                let selected = !self.use_custom_palette
                                    && self.config.theme_mode != ThemeMode::AutoOs
                                    && self.selected_curated == idx;
                                ui.horizontal(|ui| {
                                    let (swatch_rect, _) = ui.allocate_exact_size(
                                        egui::vec2(18.0, 18.0),
                                        egui::Sense::hover(),
                                    );
                                    ui.painter().rect_filled(
                                        swatch_rect,
                                        egui::CornerRadius::same(4),
                                        egui::Color32::from_rgb(rgb[0], rgb[1], rgb[2]),
                                    );
                                    ui.painter().rect_stroke(
                                        swatch_rect,
                                        egui::CornerRadius::same(4),
                                        egui::Stroke::new(
                                            if selected { 2.0 } else { 1.0 },
                                            if selected {
                                                egui::Color32::WHITE
                                            } else {
                                                egui::Color32::from_gray(120)
                                            },
                                        ),
                                        egui::StrokeKind::Inside,
                                    );
                                    if ui
                                        .selectable_label(selected, format!("{name} ({hex})"))
                                        .clicked()
                                    {
                                        self.use_custom_palette = false;
                                        self.selected_curated = idx;
                                        self.config.theme_mode = ThemeMode::Dark;
                                        changed = true;
                                    }
                                });
                            }

                            ui.separator();
                            let mut auto_os = self.config.theme_mode == ThemeMode::AutoOs;
                            if ui
                                .checkbox(
                                    &mut auto_os,
                                    "Auto-switch Day/Night palettes with OS theme",
                                )
                                .changed()
                            {
                                self.config.theme_mode = if auto_os {
                                    ThemeMode::AutoOs
                                } else {
                                    ThemeMode::Dark
                                };
                                changed = true;
                            }
                            if self.config.theme_mode == ThemeMode::AutoOs {
                                let mut light_idx =
                                    index_from_curated_palette(&self.config.light_palette);
                                let mut dark_idx =
                                    index_from_curated_palette(&self.config.dark_palette);
                                egui::ComboBox::from_label("Light Mode Palette")
                                    .selected_text(CURATED_SWATCHES[light_idx.min(8)].0)
                                    .show_ui(ui, |ui| {
                                        for (idx, (name, _, _)) in
                                            CURATED_SWATCHES.iter().enumerate()
                                        {
                                            if ui
                                                .selectable_value(&mut light_idx, idx, *name)
                                                .changed()
                                            {
                                                self.config.light_palette =
                                                    curated_palette_from_index(light_idx);
                                                changed = true;
                                            }
                                        }
                                    });
                                egui::ComboBox::from_label("Dark Mode Palette")
                                    .selected_text(CURATED_SWATCHES[dark_idx.min(8)].0)
                                    .show_ui(ui, |ui| {
                                        for (idx, (name, _, _)) in
                                            CURATED_SWATCHES.iter().enumerate()
                                        {
                                            if ui
                                                .selectable_value(&mut dark_idx, idx, *name)
                                                .changed()
                                            {
                                                self.config.dark_palette =
                                                    curated_palette_from_index(dark_idx);
                                                changed = true;
                                            }
                                        }
                                    });
                            }
                            changed |= ui
                                .checkbox(&mut self.use_custom_palette, "Custom Hex Palette")
                                .changed();
                            if self.use_custom_palette {
                                ui.horizontal(|ui| {
                                    ui.label("Surface:");
                                    changed |= ui
                                        .text_edit_singleline(&mut self.custom_palette.surface)
                                        .changed();
                                });
                                ui.horizontal(|ui| {
                                    ui.label("Minor:");
                                    changed |= ui
                                        .text_edit_singleline(&mut self.custom_palette.minor)
                                        .changed();
                                });
                                ui.horizontal(|ui| {
                                    ui.label("Major:");
                                    changed |= ui
                                        .text_edit_singleline(&mut self.custom_palette.major)
                                        .changed();
                                });
                                ui.horizontal(|ui| {
                                    ui.label("Border:");
                                    changed |= ui
                                        .text_edit_singleline(&mut self.custom_palette.border)
                                        .changed();
                                });
                                ui.horizontal(|ui| {
                                    ui.label("Guide:");
                                    changed |= ui
                                        .text_edit_singleline(&mut self.custom_palette.guide)
                                        .changed();
                                });
                                ui.horizontal(|ui| {
                                    ui.label("Text:");
                                    changed |= ui
                                        .text_edit_singleline(&mut self.custom_palette.text)
                                        .changed();
                                });
                                ui.horizontal(|ui| {
                                    ui.label("Shadow:");
                                    changed |= ui
                                        .text_edit_singleline(&mut self.custom_shadow_hex)
                                        .changed();
                                });
                            }
                        });

                    // Mode & Swiss Calendar (open by default)
                    egui::CollapsingHeader::new("Mode & Swiss Calendar")
                        .default_open(true)
                        .show(ui, |ui| {
                            let mode_label = match self.config.app_mode {
                                AppMode::CuttingMat => "Cutting Mat",
                                AppMode::SwissCalendar => "Swiss Calendar",
                                AppMode::Hybrid => "Hybrid (Mat + Calendar)",
                            };
                            egui::ComboBox::from_label("App Mode")
                                .selected_text(mode_label)
                                .show_ui(ui, |ui| {
                                    changed |= ui
                                        .selectable_value(
                                            &mut self.config.app_mode,
                                            AppMode::CuttingMat,
                                            "Cutting Mat",
                                        )
                                        .changed();
                                    changed |= ui
                                        .selectable_value(
                                            &mut self.config.app_mode,
                                            AppMode::SwissCalendar,
                                            "Swiss Calendar",
                                        )
                                        .changed();
                                    changed |= ui
                                        .selectable_value(
                                            &mut self.config.app_mode,
                                            AppMode::Hybrid,
                                            "Hybrid (Mat + Calendar)",
                                        )
                                        .changed();
                                });
                            if self.config.app_mode != AppMode::CuttingMat {
                                let style_label = match self.config.calendar.style {
                                    CalendarStyle::Auto => "Auto Adaptive",
                                    CalendarStyle::Style1GeometricCrop => "Style 1: Geometric Crop",
                                    CalendarStyle::Style2EditorialRuled => {
                                        "Style 2: Editorial Ruled"
                                    }
                                    CalendarStyle::PortraitMobile => "Portrait Mobile",
                                    CalendarStyle::FoldableTablet => "Foldable / Tablet",
                                };
                                egui::ComboBox::from_label("Calendar Style")
                                    .selected_text(style_label)
                                    .show_ui(ui, |ui| {
                                        changed |= ui
                                            .selectable_value(
                                                &mut self.config.calendar.style,
                                                CalendarStyle::Auto,
                                                "Auto Adaptive",
                                            )
                                            .changed();
                                        changed |= ui
                                            .selectable_value(
                                                &mut self.config.calendar.style,
                                                CalendarStyle::Style1GeometricCrop,
                                                "Style 1: Geometric Crop",
                                            )
                                            .changed();
                                        changed |= ui
                                            .selectable_value(
                                                &mut self.config.calendar.style,
                                                CalendarStyle::Style2EditorialRuled,
                                                "Style 2: Editorial Ruled",
                                            )
                                            .changed();
                                        changed |= ui
                                            .selectable_value(
                                                &mut self.config.calendar.style,
                                                CalendarStyle::PortraitMobile,
                                                "Portrait Mobile",
                                            )
                                            .changed();
                                        changed |= ui
                                            .selectable_value(
                                                &mut self.config.calendar.style,
                                                CalendarStyle::FoldableTablet,
                                                "Foldable / Tablet",
                                            )
                                            .changed();
                                    });
                                egui::ComboBox::from_label("Weekend Rule")
                                    .selected_text(self.config.calendar.weekend_rule.slug())
                                    .show_ui(ui, |ui| {
                                        changed |= ui
                                            .selectable_value(
                                                &mut self.config.calendar.weekend_rule,
                                                WeekendRule::SatSun,
                                                "Sat-Sun (International)",
                                            )
                                            .changed();
                                        changed |= ui
                                            .selectable_value(
                                                &mut self.config.calendar.weekend_rule,
                                                WeekendRule::FriSat,
                                                "Fri-Sat (MENA / BD)",
                                            )
                                            .changed();
                                    });
                                egui::ComboBox::from_label("Year Progress")
                                    .selected_text(format!(
                                        "{:?}",
                                        self.config.calendar.progress_mode
                                    ))
                                    .show_ui(ui, |ui| {
                                        changed |= ui
                                            .selectable_value(
                                                &mut self.config.calendar.progress_mode,
                                                YearProgressMode::MonthlyRange,
                                                "Monthly Range (0-8%)",
                                            )
                                            .changed();
                                        changed |= ui
                                            .selectable_value(
                                                &mut self.config.calendar.progress_mode,
                                                YearProgressMode::LiveExact,
                                                "Live Exact (%)",
                                            )
                                            .changed();
                                    });
                                changed |= ui
                                    .checkbox(
                                        &mut self.config.calendar.show_today_highlight,
                                        "Live Today Highlight",
                                    )
                                    .changed();
                                changed |= ui
                                    .checkbox(
                                        &mut self.config.calendar.show_date_stream_on_tablet,
                                        "Show Date Stream on Tablet",
                                    )
                                    .changed();
                            }
                        });

                    // Visual Mode & Shadows (open by default)
                    egui::CollapsingHeader::new("Surface & Shadows")
                        .default_open(true)
                        .show(ui, |ui| {
                            egui::ComboBox::from_label("Visual Mode")
                                .selected_text(format!("{:?}", self.config.visual_mode))
                                .show_ui(ui, |ui| {
                                    changed |= ui
                                        .selectable_value(
                                            &mut self.config.visual_mode,
                                            VisualMode::Flat,
                                            "Flat",
                                        )
                                        .changed();
                                    changed |= ui
                                        .selectable_value(
                                            &mut self.config.visual_mode,
                                            VisualMode::FullShadow,
                                            "FullShadow",
                                        )
                                        .changed();
                                });

                            egui::ComboBox::from_label("Shadow Profile")
                                .selected_text(format!("{:?}", self.config.shadow_profile))
                                .show_ui(ui, |ui| {
                                    changed |= ui
                                        .selectable_value(
                                            &mut self.config.shadow_profile,
                                            ShadowProfile::WindowBlinds,
                                            "WindowBlinds",
                                        )
                                        .changed();
                                    changed |= ui
                                        .selectable_value(
                                            &mut self.config.shadow_profile,
                                            ShadowProfile::BotanicalCanopy,
                                            "BotanicalCanopy",
                                        )
                                        .changed();
                                    changed |= ui
                                        .selectable_value(
                                            &mut self.config.shadow_profile,
                                            ShadowProfile::DiagonalDappled,
                                            "DiagonalDappled",
                                        )
                                        .changed();
                                    changed |= ui
                                        .selectable_value(
                                            &mut self.config.shadow_profile,
                                            ShadowProfile::StudioVignette,
                                            "StudioVignette",
                                        )
                                        .changed();
                                });

                            changed |= ui
                                .add(
                                    egui::Slider::new(
                                        &mut self.config.shadow_angle_deg,
                                        0.0..=360.0,
                                    )
                                    .text("Shadow Angle (°)"),
                                )
                                .changed();
                            changed |= ui
                                .add(
                                    egui::Slider::new(&mut self.config.shadow_softness, 0.0..=1.0)
                                        .text("Shadow Softness"),
                                )
                                .changed();
                            changed |= ui
                                .add(
                                    egui::Slider::new(&mut self.config.shadow_opacity, 0.0..=1.0)
                                        .text("Shadow Opacity"),
                                )
                                .changed();
                            changed |= ui
                                .add(
                                    egui::Slider::new(&mut self.config.grain_opacity, 0.0..=0.04)
                                        .text("Grain Opacity"),
                                )
                                .changed();
                        });

                    // Grid & Rulers
                    ui.collapsing("Grid & Rulers", |ui| {
                        changed |= ui
                            .add(
                                egui::Slider::new(&mut self.config.target_cell_px, 8..=512)
                                    .text("Cell Size (px)"),
                            )
                            .changed();

                        egui::ComboBox::from_label("Alignment")
                            .selected_text(format!("{:?}", self.config.alignment_mode))
                            .show_ui(ui, |ui| {
                                changed |= ui
                                    .selectable_value(
                                        &mut self.config.alignment_mode,
                                        AlignmentMode::PixelPerfectSymmetric,
                                        "PixelPerfectSymmetric",
                                    )
                                    .changed();
                                changed |= ui
                                    .selectable_value(
                                        &mut self.config.alignment_mode,
                                        AlignmentMode::PhysicalOneToOne,
                                        "PhysicalOneToOne",
                                    )
                                    .changed();
                            });

                        egui::ComboBox::from_label("Units")
                            .selected_text(format!("{:?}", self.config.measurement_system))
                            .show_ui(ui, |ui| {
                                changed |= ui
                                    .selectable_value(
                                        &mut self.config.measurement_system,
                                        MeasurementSystem::Metric,
                                        "Metric (mm/cm)",
                                    )
                                    .changed();
                                changed |= ui
                                    .selectable_value(
                                        &mut self.config.measurement_system,
                                        MeasurementSystem::Imperial,
                                        "Imperial (in)",
                                    )
                                    .changed();
                            });

                        egui::ComboBox::from_label("Ruler Placement")
                            .selected_text(format!("{:?}", self.config.ruler_placement))
                            .show_ui(ui, |ui| {
                                changed |= ui
                                    .selectable_value(
                                        &mut self.config.ruler_placement,
                                        RulerPlacement::AllFour,
                                        "AllFour",
                                    )
                                    .changed();
                                changed |= ui
                                    .selectable_value(
                                        &mut self.config.ruler_placement,
                                        RulerPlacement::TopLeft,
                                        "TopLeft",
                                    )
                                    .changed();
                                changed |= ui
                                    .selectable_value(
                                        &mut self.config.ruler_placement,
                                        RulerPlacement::None,
                                        "None",
                                    )
                                    .changed();
                            });

                        egui::ComboBox::from_label("Grid Variant")
                            .selected_text(format!("{:?}", self.config.grid_variant))
                            .show_ui(ui, |ui| {
                                changed |= ui
                                    .selectable_value(
                                        &mut self.config.grid_variant,
                                        GridVariant::Lines,
                                        "Lines",
                                    )
                                    .changed();
                                changed |= ui
                                    .selectable_value(
                                        &mut self.config.grid_variant,
                                        GridVariant::Crosshairs,
                                        "Crosshairs",
                                    )
                                    .changed();
                                changed |= ui
                                    .selectable_value(
                                        &mut self.config.grid_variant,
                                        GridVariant::Dots,
                                        "Dots",
                                    )
                                    .changed();
                            });

                        changed |= ui
                            .checkbox(&mut self.config.show_micro_ticks, "Micro Ticks")
                            .changed();
                        changed |= ui
                            .checkbox(
                                &mut self.config.show_angle_guides,
                                "Angle Guides (30/45/60°)",
                            )
                            .changed();
                        changed |= ui
                            .checkbox(&mut self.config.show_center_crosshair, "Center Crosshair")
                            .changed();

                        ui.label("Paper & Frame Guides:");
                        for (idx, (_, label)) in ALL_PAPER_GUIDES.iter().enumerate() {
                            changed |= ui.checkbox(&mut self.paper_flags[idx], *label).changed();
                        }

                        ui.horizontal(|ui| {
                            ui.label("Corner Stamp:");
                            changed |= ui
                                .text_edit_singleline(&mut self.corner_stamp_buf)
                                .changed();
                        });
                    });

                    // OLED Shift & Solar Sync
                    ui.collapsing("OLED Protection & Solar Sync", |ui| {
                        changed |= ui
                            .checkbox(&mut self.config.oled_shift.enabled, "OLED Pixel Shift")
                            .changed();
                        changed |= ui
                            .add(
                                egui::Slider::new(&mut self.config.oled_shift.max_shift_px, 0..=6)
                                    .text("Max Shift (px)"),
                            )
                            .changed();
                        ui.separator();
                        changed |= ui
                            .checkbox(&mut self.config.solar_sync.enabled, "Offline Solar Sync")
                            .changed();
                        changed |= ui
                            .add(
                                egui::Slider::new(
                                    &mut self.config.solar_sync.latitude_deg,
                                    -66.5..=66.5,
                                )
                                .text("Latitude (°)"),
                            )
                            .changed();
                        changed |= ui
                            .add(
                                egui::Slider::new(
                                    &mut self.config.solar_sync.tz_offset_minutes,
                                    -720..=840,
                                )
                                .text("UTC Offset (min)"),
                            )
                            .changed();
                    });

                    // ISO/IEC 7810 ID-1 Calibration
                    ui.collapsing("1:1 Credit-Card Calibration", |ui| {
                        ui.label(
                            "Hold a standard ISO/IEC 7810 ID-1 card (85.60 × 53.98 mm) \
                             against the box below and adjust until edges match.",
                        );
                        changed |= ui
                            .checkbox(&mut self.show_calibration_box, "Show Calibration Box")
                            .changed();
                        changed |= ui
                            .add(
                                egui::Slider::new(&mut self.card_width_px, 135.0..=800.0)
                                    .text("Card Width (px)"),
                            )
                            .changed();
                        if let Ok(ppi) = compute_credit_card_ppi(self.card_width_px) {
                            ui.label(format!("Computed density: {ppi:.1} PPI"));
                        } else {
                            ui.label("Density outside valid 40..=600 PPI range.");
                        }
                    });

                    ui.separator();
                    changed |= ui
                        .checkbox(&mut self.config.debug_overlay, "Debug Overlay")
                        .changed();

                    ui.separator();
                    if ui.button("Save & Apply").clicked() {
                        self.save_config();
                    }
                    if let Some(status) = &self.status_message {
                        ui.small(status);
                    }
                });
            });

        egui::CentralPanel::default().show(ui, |ui| {
            ui.heading("Live Cutting-Mat Preview");
            if let Some(err) = &self.preview_error {
                ui.colored_label(egui::Color32::LIGHT_RED, err);
            } else if let Some(tex) = &self.preview_texture {
                let avail = ui.available_size();
                let scale = (avail.x / PREVIEW_WIDTH as f32)
                    .min(
                        (avail.y
                            - if self.show_calibration_box {
                                260.0
                            } else {
                                40.0
                            })
                            / PREVIEW_HEIGHT as f32,
                    )
                    .max(0.25);
                let size = egui::vec2(PREVIEW_WIDTH as f32 * scale, PREVIEW_HEIGHT as f32 * scale);
                ui.image((tex.id(), size));
            }

            if self.show_calibration_box {
                ui.separator();
                ui.label("ISO/IEC 7810 ID-1 Reference Card (85.60 × 53.98 mm)");
                let card_w = self.card_width_px as f32;
                let card_h = card_w * (ISO_ID1_CARD_HEIGHT_MM / ISO_ID1_CARD_WIDTH_MM) as f32;
                let (rect, _response) = ui.allocate_exact_size(
                    egui::vec2(card_w.max(60.0), card_h.max(40.0)),
                    egui::Sense::hover(),
                );
                let painter = ui.painter();
                painter.rect_filled(
                    rect,
                    egui::CornerRadius::same(8),
                    egui::Color32::from_rgba_unmultiplied(40, 120, 96, 110),
                );
                painter.rect_stroke(
                    rect,
                    egui::CornerRadius::same(8),
                    egui::Stroke::new(2.0, egui::Color32::from_rgb(175, 224, 200)),
                    egui::StrokeKind::Inside,
                );
                painter.text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    format!("{:.1} × {:.1} px", card_w, card_h),
                    egui::FontId::monospace(14.0),
                    egui::Color32::WHITE,
                );
            }
            if let Some(until) = self.hud_until {
                if Instant::now() < until {
                    egui::Area::new(egui::Id::unique("gridmat_center_glass_hud"))
                        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                        .interactable(false)
                        .show(&ctx, |ui| {
                            egui::Frame::NONE
                                .fill(egui::Color32::from_rgba_unmultiplied(22, 26, 33, 192))
                                .stroke(egui::Stroke::new(
                                    1.2,
                                    egui::Color32::from_rgba_unmultiplied(255, 255, 255, 130),
                                ))
                                .corner_radius(egui::CornerRadius::same(18))
                                .inner_margin(egui::Margin::symmetric(22, 14))
                                .show(ui, |ui| {
                                    ui.label(
                                        egui::RichText::new("GRIDMAT · LIVE UPDATE")
                                            .size(10.0)
                                            .color(egui::Color32::from_rgb(220, 228, 240)),
                                    );
                                    ui.label(
                                        egui::RichText::new(format!("{:?}", self.config.app_mode))
                                            .size(16.0)
                                            .strong()
                                            .color(egui::Color32::WHITE),
                                    );
                                    ui.label(
                                        egui::RichText::new("Applied · 0 old versions kept")
                                            .size(11.0)
                                            .color(egui::Color32::from_rgb(200, 210, 222)),
                                    );
                                });
                        });
                    ctx.request_repaint_after(Duration::from_millis(50));
                } else {
                    self.hud_until = None;
                }
            }
        });

        if changed {
            self.preview_dirty = true;
            let now = Instant::now();
            self.last_edit_at = Some(now);
            self.hud_until = Some(now + Duration::from_millis(1800));
            ctx.request_repaint();
        }
        if let Some(edited) = self.last_edit_at {
            if edited.elapsed() >= Duration::from_millis(250) {
                self.last_edit_at = None;
                self.save_config();
            } else {
                ctx.request_repaint_after(Duration::from_millis(60));
            }
        }
    }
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
