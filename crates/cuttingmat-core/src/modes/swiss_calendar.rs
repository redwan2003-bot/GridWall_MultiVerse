//! Pure-Rust Swiss International Typographic Calendar renderer (`#![forbid(unsafe_code)]`).
//!
//! Supports Style 1 (Geometric Crop), Style 2 (Editorial Ruled), Portrait Mobile
//! (hyphenated month + Lock Screen clock safe area), Foldable/Tablet adaptive layouts,
//! and Hybrid overlay composition over the Cutting Mat frame.

use tiny_skia::{FillRule, Paint, PathBuilder, PixmapMut, Rect, Stroke, Transform};

use crate::calendar::locale::{
    format_date_token, format_month_year_stack, month_hyphenated_lines, spelled_count,
    spelled_day_count, DateFormat,
};
use crate::calendar::math::{
    compute_month_summary, format_swiss_clock, month_days_list, resolve_effective_date,
    resolve_effective_time_hm, LocalDate, MonthSummary,
};
use crate::config::{CalendarStyle, MatConfig, RenderError, RuntimeState, YearProgressMode};
use crate::geometry::{DisplayGeometry, GridLayout};
use crate::palette::{palette_accent_color, ResolvedPalette, RgbaColor};
use crate::typography::{wrap_date_tokens, DateTokenSpan, GlyphCache};

/// Concrete layout variant resolved from user preference and live display aspect ratio.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResolvedCalendarStyle {
    Style1GeometricCrop,
    Style2EditorialRuled,
    PortraitMobile,
    FoldableTablet,
}

/// Resolves the active Swiss layout from `config.style` and live canvas aspect ratio.
pub fn resolve_calendar_style(
    requested: CalendarStyle,
    width_px: u32,
    height_px: u32,
) -> ResolvedCalendarStyle {
    match requested {
        CalendarStyle::Style1GeometricCrop => ResolvedCalendarStyle::Style1GeometricCrop,
        CalendarStyle::Style2EditorialRuled => ResolvedCalendarStyle::Style2EditorialRuled,
        CalendarStyle::PortraitMobile => ResolvedCalendarStyle::PortraitMobile,
        CalendarStyle::FoldableTablet => ResolvedCalendarStyle::FoldableTablet,
        CalendarStyle::Auto => {
            let aspect = width_px as f32 / height_px.max(1) as f32;
            if aspect < 0.78 {
                ResolvedCalendarStyle::PortraitMobile
            } else if aspect < 1.25 {
                ResolvedCalendarStyle::FoldableTablet
            } else {
                ResolvedCalendarStyle::Style1GeometricCrop
            }
        }
    }
}

/// Renders the Swiss Typographic Calendar onto `pixels`.
///
/// When `hybrid_overlay` is `true`, draws a subtle matte scrim inside `layout.grid_rect`
/// rather than replacing the underlying Cutting Mat grid frame.
#[allow(clippy::too_many_arguments)]
pub fn render_swiss_overlay(
    pixels: &mut [u8],
    display: &DisplayGeometry,
    layout: &GridLayout,
    cfg: &MatConfig,
    runtime: &RuntimeState,
    palette: &ResolvedPalette,
    hybrid_overlay: bool,
) -> Result<(), RenderError> {
    let w = display.width_px as usize;
    let h = display.height_px as usize;
    if w == 0 || h == 0 {
        return Ok(());
    }

    let date = resolve_effective_date(&cfg.calendar, runtime);
    let summary = compute_month_summary(date, cfg.calendar.weekend_rule);
    let style = resolve_calendar_style(cfg.calendar.style, display.width_px, display.height_px);
    let accent = palette_accent_color(cfg.active_palette(runtime.os_dark_mode), palette);
    let ink = palette.text;
    let ink_muted = RgbaColor::new(ink.r, ink.g, ink.b, 195);
    let rule_color = RgbaColor::new(ink.r, ink.g, ink.b, if hybrid_overlay { 46 } else { 38 });
    let today_bg = if accent.a == 255 { accent } else { ink };
    let today_fg = if RgbaColor::contrast_ratio(today_bg, palette.surface) > 2.5 {
        palette.surface
    } else {
        RgbaColor::rgb(0x11, 0x12, 0x14)
    };

    // Bounds respect safe insets + mandatory 24px bottom clearance + OLED shift.
    let ox = layout.oled_shift_x as f32;
    let oy = layout.oled_shift_y as f32;
    let min_dim = (w.min(h)) as f32;

    let (base_left, base_top, base_right, base_bottom) = if hybrid_overlay {
        let pad = (min_dim * 0.032).max(20.0);
        (
            layout.grid_rect.x as f32 + pad,
            layout.grid_rect.y as f32 + pad,
            (layout.grid_rect.x + layout.grid_rect.width) as f32 - pad,
            (layout.grid_rect.y + layout.grid_rect.height) as f32 - pad,
        )
    } else {
        let margin = (min_dim * 0.045).max(24.0);
        let left = (display.safe_insets.left as f32).max(margin);
        let top = (display.safe_insets.top as f32).max(margin);
        let right = w as f32 - (display.safe_insets.right as f32).max(margin);
        let bottom = h as f32
            - (display.safe_insets.bottom as f32)
                .max(24.0)
                .max(min_dim * 0.04);
        (left, top, right, bottom)
    };

    if hybrid_overlay {
        // Subtle scrim keeps calendar copy crisp while preserving the cutting-mat rulers.
        let scrim = RgbaColor::new(palette.surface.r, palette.surface.g, palette.surface.b, 185);
        fill_rect_rgba(
            pixels,
            display.width_px,
            display.height_px,
            [
                layout.grid_rect.x as f32 + ox,
                layout.grid_rect.y as f32 + oy,
                layout.grid_rect.width as f32,
                layout.grid_rect.height as f32,
            ],
            scrim,
        );
    }

    let safe_x0 = (base_left + ox).clamp(4.0, (w as f32 - 40.0).max(4.0));
    let safe_y0 = (base_top + oy).clamp(4.0, (h as f32 - 40.0).max(4.0));
    let safe_x1 = (base_right + ox).clamp(safe_x0 + 32.0, (w as f32 - 4.0).max(safe_x0 + 32.0));
    let safe_y1 = (base_bottom + oy).clamp(safe_y0 + 32.0, (h as f32 - 4.0).max(safe_y0 + 32.0));
    let usable_w = (safe_x1 - safe_x0).max(32.0);
    let usable_h = (safe_y1 - safe_y0).max(32.0);

    let mut cache = GlyphCache::new()?;

    match style {
        ResolvedCalendarStyle::Style1GeometricCrop => {
            if !hybrid_overlay {
                draw_swiss_grid(pixels, w, h, 12, 6, rule_color);
                draw_style1_geometric_shapes(
                    pixels,
                    display.width_px,
                    display.height_px,
                    accent,
                    ink,
                    ox,
                    oy,
                );
            }
            render_style1(
                pixels, w, h, &mut cache, &summary, date, cfg, runtime, safe_x0, safe_y0, safe_x1,
                safe_y1, usable_w, usable_h, min_dim, ink, ink_muted, rule_color, accent, today_bg,
                today_fg,
            );
        }
        ResolvedCalendarStyle::Style2EditorialRuled => {
            if !hybrid_overlay {
                draw_horizontal_rules(pixels, w, h, 8, rule_color);
            }
            render_style2(
                pixels, w, h, &mut cache, &summary, date, cfg, runtime, safe_x0, safe_y0, safe_x1,
                safe_y1, usable_w, usable_h, min_dim, ink, ink_muted, rule_color, accent, today_bg,
                today_fg,
            );
        }
        ResolvedCalendarStyle::PortraitMobile => {
            if !hybrid_overlay {
                draw_horizontal_rules(pixels, w, h, 10, rule_color);
            }
            render_portrait_mobile(
                pixels, w, h, &mut cache, &summary, date, display, cfg, runtime, safe_x0, safe_x1,
                safe_y1, usable_w, ink, ink_muted, rule_color, accent,
            );
        }
        ResolvedCalendarStyle::FoldableTablet => {
            if !hybrid_overlay {
                draw_horizontal_rules(pixels, w, h, 8, rule_color);
            }
            render_foldable_tablet(
                pixels, w, h, &mut cache, &summary, date, cfg, runtime, safe_x0, safe_y0, safe_x1,
                safe_y1, usable_w, usable_h, min_dim, ink, ink_muted, rule_color, accent, today_bg,
                today_fg,
            );
        }
    }

    Ok(())
}

/// Renders a matte Swiss instrument timepiece card over pure `CuttingMat` mode when
/// `cfg.calendar.show_clock` is enabled.
pub fn render_cutting_mat_clock(
    pixels: &mut [u8],
    display: &DisplayGeometry,
    layout: &GridLayout,
    cfg: &MatConfig,
    runtime: &RuntimeState,
    palette: &ResolvedPalette,
) -> Result<(), RenderError> {
    if !cfg.calendar.show_clock {
        return Ok(());
    }
    let w = display.width_px as usize;
    let h = display.height_px as usize;
    if w < 80 || h < 80 {
        return Ok(());
    }
    let min_dim = w.min(h) as f32;
    let ox = layout.oled_shift_x as f32;
    let oy = layout.oled_shift_y as f32;
    let (hour, minute) = resolve_effective_time_hm(&cfg.calendar, runtime);
    let (hm, meridiem) = format_swiss_clock(hour, minute, cfg.calendar.clock_24h);
    let date = resolve_effective_date(&cfg.calendar, runtime);
    let sub_label = format!(
        "{} · {}",
        date.to_iso_string(),
        date.weekday().as_name().to_uppercase()
    );
    let accent = palette_accent_color(cfg.active_palette(runtime.os_dark_mode), palette);
    let ink = palette.text;
    let ink_muted = RgbaColor::new(ink.r, ink.g, ink.b, 192);
    let mer_color = if accent.a == 255 { accent } else { ink_muted };

    let mut cache = GlyphCache::new()?;
    let max_card_w = (layout.grid_rect.width as f32 * 0.86).max(64.0);
    let clock_px = fit_font_size(
        &mut cache,
        &hm,
        (min_dim * 0.082).clamp(20.0, 160.0),
        max_card_w * 0.72,
    );
    let mer_px = (clock_px * 0.36).clamp(10.0, 64.0);
    let sub_px = (clock_px * 0.24).clamp(10.0, 36.0);

    let hm_w = cache.measure_width_display(&hm, clock_px);
    let mer_gap = if meridiem.is_some() {
        clock_px * 0.16
    } else {
        0.0
    };
    let mer_w = meridiem.map_or(0.0, |m| cache.measure_width_display(m, mer_px));
    let clock_row_w = hm_w + mer_gap + mer_w;
    let sub_w = cache.measure_width_display(&sub_label, sub_px);

    let pad_x = (clock_px * 0.42).clamp(14.0, 54.0);
    let pad_y = (clock_px * 0.34).clamp(12.0, 44.0);
    let gap_sub = (sub_px * 1.35).clamp(12.0, 46.0);
    let card_w = (clock_row_w.max(sub_w) + pad_x * 2.0).min(w as f32 - 16.0);
    let card_h = pad_y * 2.0 + clock_px * 0.84 + gap_sub;

    let gx = layout.grid_rect.x as f32;
    let gy = layout.grid_rect.y as f32;
    let gw = layout.grid_rect.width as f32;
    let gh = layout.grid_rect.height as f32;

    let card_x = (gx + (gw - card_w) * 0.5 + ox).clamp(4.0, (w as f32 - card_w - 4.0).max(4.0));
    let preferred_cy = (gy + gh * 0.30).max(display.safe_insets.top as f32 + min_dim * 0.12);
    let card_y = (preferred_cy - card_h * 0.5 + oy).clamp(4.0, (h as f32 - card_h - 4.0).max(4.0));

    let card_bg = RgbaColor::new(palette.surface.r, palette.surface.g, palette.surface.b, 232);
    fill_rect_rgba(
        pixels,
        display.width_px,
        display.height_px,
        [card_x, card_y, card_w, card_h],
        card_bg,
    );
    draw_rule_line(
        pixels,
        w,
        h,
        card_x,
        card_x + card_w,
        card_y,
        palette.border,
    );
    draw_rule_line(
        pixels,
        w,
        h,
        card_x,
        card_x + card_w,
        card_y + card_h,
        palette.border,
    );
    draw_vline_segment_alpha(
        pixels,
        w,
        h,
        card_x,
        card_y,
        card_y + card_h,
        palette.border,
    );
    draw_vline_segment_alpha(
        pixels,
        w,
        h,
        card_x + card_w,
        card_y,
        card_y + card_h,
        palette.border,
    );

    let time_baseline = card_y + pad_y + clock_px * 0.78;
    let time_x = card_x + (card_w - clock_row_w) * 0.5;
    cache.draw_text_display(pixels, w, h, &hm, time_x, time_baseline, clock_px, ink);
    if let Some(m) = meridiem {
        cache.draw_text_display(
            pixels,
            w,
            h,
            m,
            time_x + hm_w + mer_gap,
            time_baseline,
            mer_px,
            mer_color,
        );
    }

    let sub_x = card_x + (card_w - sub_w) * 0.5;
    let sub_y = time_baseline + gap_sub;
    cache.draw_text_display(pixels, w, h, &sub_label, sub_x, sub_y, sub_px, ink_muted);
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn draw_inline_clock(
    pixels: &mut [u8],
    w: usize,
    h: usize,
    cache: &mut GlyphCache,
    cfg: &MatConfig,
    runtime: &RuntimeState,
    x: f32,
    baseline_y: f32,
    clock_px: f32,
    max_width: f32,
    ink: RgbaColor,
    mer_color: RgbaColor,
    mer_scale: f32,
) -> f32 {
    let (hour, minute) = resolve_effective_time_hm(&cfg.calendar, runtime);
    let (hm, meridiem) = format_swiss_clock(hour, minute, cfg.calendar.clock_24h);
    let fit_px = fit_font_size(cache, &hm, clock_px, max_width);
    cache.draw_text_display(pixels, w, h, &hm, x, baseline_y, fit_px, ink);
    if let Some(m) = meridiem {
        let hm_w = cache.measure_width_display(&hm, fit_px);
        let mer_px = (fit_px * mer_scale).clamp(10.0, 96.0);
        cache.draw_text_display(
            pixels,
            w,
            h,
            m,
            x + hm_w + fit_px * 0.16,
            baseline_y,
            mer_px,
            mer_color,
        );
    }
    fit_px
}

#[allow(clippy::too_many_arguments)]
fn render_style1(
    pixels: &mut [u8],
    w: usize,
    h: usize,
    cache: &mut GlyphCache,
    summary: &MonthSummary,
    date: LocalDate,
    cfg: &MatConfig,
    runtime: &RuntimeState,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    usable_w: f32,
    usable_h: f32,
    min_dim: f32,
    ink: RgbaColor,
    ink_muted: RgbaColor,
    rule_color: RgbaColor,
    accent: RgbaColor,
    today_bg: RgbaColor,
    today_fg: RgbaColor,
) {
    // Oversized cropped background numeral at bottom-right (clamped strictly <= 420px).
    let bg_num_size = (h as f32 * 0.42).clamp(96.0, 420.0);
    let num_str = format!("{:02}", summary.month);
    let num_w = cache.measure_width_display(&num_str, bg_num_size);
    let num_color = RgbaColor::new(accent.r, accent.g, accent.b, accent.a.min(92));
    cache.draw_text_display(
        pixels,
        w,
        h,
        &num_str,
        w as f32 - num_w * 0.78,
        h as f32 + bg_num_size * 0.06,
        bg_num_size,
        num_color,
    );

    // Top metadata row
    let meta_px = (min_dim * 0.019).clamp(11.0, 44.0);
    let line_h = meta_px * 1.32;
    cache.draw_text_display(pixels, w, h, &summary.issue, x0, y0 + meta_px, meta_px, ink);

    let (prog_l1, prog_l2) = format_progress_lines(summary, cfg.calendar.progress_mode);
    let prog_x = x0 + usable_w * 0.34;
    cache.draw_text_display(pixels, w, h, &prog_l1, prog_x, y0 + meta_px, meta_px, ink);
    cache.draw_text_display(
        pixels,
        w,
        h,
        &prog_l2,
        prog_x,
        y0 + meta_px + line_h,
        meta_px,
        ink_muted,
    );

    // Optional Swiss typographic clock above month title
    if cfg.calendar.show_clock {
        let mer_color = if accent.a == 255 { accent } else { ink_muted };
        let clock_px = (min_dim * 0.068).clamp(18.0, 140.0);
        draw_inline_clock(
            pixels,
            w,
            h,
            cache,
            cfg,
            runtime,
            x0,
            y0 + usable_h * 0.255,
            clock_px,
            usable_w * 0.48,
            ink,
            mer_color,
            0.38,
        );
    }

    // Mid-left large month title
    let title_px = fit_font_size(
        cache,
        &summary.month_name,
        (min_dim * 0.135).clamp(24.0, 260.0),
        usable_w * 0.62,
    );
    let title_y = y0 + usable_h * 0.42;
    cache.draw_text_display(
        pixels,
        w,
        h,
        &summary.month_name,
        x0,
        title_y,
        title_px,
        ink,
    );

    // Right-center editorial block
    let edit_px = (min_dim * 0.025).clamp(11.0, 56.0);
    let edit_lh = edit_px * 1.24;
    let edit_x = x0 + usable_w * 0.68;
    let mut ey = y0 + usable_h * 0.28;

    draw_rule_line(pixels, w, h, edit_x, x1, ey - edit_px * 0.9, rule_color);
    let begins = format!("Begins {}", summary.first_weekday);
    let ends = format!("Ends {}", summary.last_weekday);
    cache.draw_text_display(pixels, w, h, &begins, edit_x, ey, edit_px, ink);
    ey += edit_lh;
    cache.draw_text_display(pixels, w, h, &ends, edit_x, ey, edit_px, ink_muted);
    ey += edit_lh * 1.65;

    let day_word = spelled_day_count(summary.days_in_month);
    cache.draw_text_display(pixels, w, h, day_word, edit_x, ey, edit_px, ink);
    ey += edit_lh;
    cache.draw_text_display(pixels, w, h, "Days", edit_x, ey, edit_px, ink_muted);
    ey += edit_lh * 1.65;

    let wk_word = spelled_count(summary.weekend_count);
    cache.draw_text_display(pixels, w, h, wk_word, edit_x, ey, edit_px, ink);
    ey += edit_lh;
    cache.draw_text_display(pixels, w, h, "Weekends", edit_x, ey, edit_px, ink_muted);
    ey += edit_lh * 1.65;

    let (m_stack, y_stack) = format_month_year_stack(summary.month, summary.year);
    cache.draw_text_display(pixels, w, h, &m_stack, edit_x, ey, edit_px * 1.15, ink);
    ey += edit_lh * 1.15;
    cache.draw_text_display(
        pixels,
        w,
        h,
        &y_stack,
        edit_x,
        ey,
        edit_px * 1.15,
        ink_muted,
    );

    // Bottom-left inline slash-separated date stream
    let stream_px = (min_dim * 0.0175).clamp(10.0, 38.0);
    draw_inline_date_stream(
        pixels,
        w,
        h,
        cache,
        summary,
        date,
        cfg.calendar.show_today_highlight,
        x0,
        y1,
        usable_w * 0.65,
        stream_px,
        ink,
        ink_muted,
        today_bg,
        today_fg,
    );
}

#[allow(clippy::too_many_arguments)]
fn render_style2(
    pixels: &mut [u8],
    w: usize,
    h: usize,
    cache: &mut GlyphCache,
    summary: &MonthSummary,
    date: LocalDate,
    cfg: &MatConfig,
    runtime: &RuntimeState,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    usable_w: f32,
    usable_h: f32,
    min_dim: f32,
    ink: RgbaColor,
    ink_muted: RgbaColor,
    rule_color: RgbaColor,
    accent: RgbaColor,
    today_bg: RgbaColor,
    today_fg: RgbaColor,
) {
    // Top 3-column editorial metadata row
    let meta_px = (min_dim * 0.021).clamp(11.0, 46.0);
    let line_h = meta_px * 1.32;
    let col1 = x0;
    let col2 = x0 + usable_w * 0.36;
    let col3_label = &summary.issue;
    let col3_w = cache.measure_width_display(col3_label, meta_px);
    let col3 = (x1 - col3_w).max(col2 + 80.0);

    let d_label = format!("{} Days", summary.days_in_month);
    let wk_label = format!("{} Weekends", summary.weekend_count);
    cache.draw_text_display(pixels, w, h, &d_label, col1, y0 + meta_px, meta_px, ink);
    cache.draw_text_display(
        pixels,
        w,
        h,
        &wk_label,
        col1,
        y0 + meta_px + line_h,
        meta_px,
        ink_muted,
    );

    let begins = format!("Begins {}", summary.first_weekday);
    let ends = format!("Ends {}", summary.last_weekday);
    cache.draw_text_display(pixels, w, h, &begins, col2, y0 + meta_px, meta_px, ink);
    cache.draw_text_display(
        pixels,
        w,
        h,
        &ends,
        col2,
        y0 + meta_px + line_h,
        meta_px,
        ink_muted,
    );

    cache.draw_text_display(pixels, w, h, col3_label, col3, y0 + meta_px, meta_px, ink);
    let (prog_l1, prog_l2) = format_progress_lines(summary, cfg.calendar.progress_mode);
    let prog_line = format!("{prog_l1} {prog_l2}");
    let prog_w = cache.measure_width_display(&prog_line, meta_px * 0.78);
    cache.draw_text_display(
        pixels,
        w,
        h,
        &prog_line,
        (x1 - prog_w).max(col2),
        y0 + meta_px + line_h,
        meta_px * 0.78,
        ink_muted,
    );

    let header_rule_y = y0 + meta_px + line_h * 1.65;
    draw_rule_line(pixels, w, h, x0, x1, header_rule_y, rule_color);

    // Optional Swiss typographic clock above month title
    if cfg.calendar.show_clock {
        let mer_color = if accent.a == 255 { accent } else { ink_muted };
        let clock_px = (min_dim * 0.068).clamp(18.0, 140.0);
        draw_inline_clock(
            pixels,
            w,
            h,
            cache,
            cfg,
            runtime,
            x0,
            y0 + usable_h * 0.255,
            clock_px,
            usable_w * 0.48,
            ink,
            mer_color,
            0.38,
        );
    }

    // Mid-left large month title
    let title_px = fit_font_size(
        cache,
        &summary.month_name,
        (min_dim * 0.14).clamp(24.0, 260.0),
        usable_w * 0.76,
    );
    let title_y = y0 + usable_h * 0.44;
    cache.draw_text_display(
        pixels,
        w,
        h,
        &summary.month_name,
        x0,
        title_y,
        title_px,
        ink,
    );

    // Large upright uncropped bottom-right month numeral
    let num_str = format!("{:02}", summary.month);
    let num_px = (min_dim * 0.30).clamp(64.0, 420.0);
    let num_w = cache.measure_width_display(&num_str, num_px);
    cache.draw_text_display(
        pixels,
        w,
        h,
        &num_str,
        (x1 - num_w).max(x0 + usable_w * 0.58),
        y1 - num_px * 0.04,
        num_px,
        ink,
    );

    // Bottom-left inline date stream
    let stream_px = (min_dim * 0.018).clamp(10.0, 38.0);
    draw_inline_date_stream(
        pixels,
        w,
        h,
        cache,
        summary,
        date,
        cfg.calendar.show_today_highlight,
        x0,
        y1,
        usable_w * 0.60,
        stream_px,
        ink,
        ink_muted,
        today_bg,
        today_fg,
    );
}

#[allow(clippy::too_many_arguments)]
fn render_portrait_mobile(
    pixels: &mut [u8],
    w: usize,
    h: usize,
    cache: &mut GlyphCache,
    summary: &MonthSummary,
    date: LocalDate,
    display: &DisplayGeometry,
    cfg: &MatConfig,
    runtime: &RuntimeState,
    x0: f32,
    x1: f32,
    y1: f32,
    usable_w: f32,
    ink: RgbaColor,
    ink_muted: RgbaColor,
    rule_color: RgbaColor,
    accent: RgbaColor,
) {
    // Mandatory Lock Screen clock & Dynamic Island top clearance (`>= max(safe_insets.top, 0.24*H)`).
    let safe_top_y = (display.safe_insets.top as f32).max(h as f32 * 0.24);
    let base_title_px = (w as f32 * 0.175).clamp(28.0, 340.0);
    let (line1, line2_opt) = month_hyphenated_lines(summary.month);

    let max_title_w = usable_w * 0.96;
    let l1_fit = fit_font_size(cache, line1, base_title_px, max_title_w);
    let title_px = match line2_opt {
        Some(l2) => fit_font_size(cache, l2, l1_fit, max_title_w),
        None => l1_fit,
    };

    let mut cur_y = safe_top_y + title_px;
    cache.draw_text_display(pixels, w, h, line1, x0, cur_y, title_px, ink);
    if let Some(l2) = line2_opt {
        cur_y += title_px * 1.06;
        cache.draw_text_display(pixels, w, h, l2, x0, cur_y, title_px, ink);
    }

    // Subtle year-progress line beneath the month title
    let meta_px = (w as f32 * 0.036).clamp(12.0, 68.0);
    let (prog_l1, prog_l2) = format_progress_lines(summary, cfg.calendar.progress_mode);
    let prog_line = format!("{prog_l1} {prog_l2}");
    draw_rule_line(pixels, w, h, x0, x1, cur_y + meta_px * 0.9, rule_color);
    cache.draw_text_display(
        pixels,
        w,
        h,
        &prog_line,
        x0,
        cur_y + meta_px * 2.25,
        meta_px * 0.88,
        ink_muted,
    );

    if cfg.calendar.show_today_highlight {
        let today_label = format!("Today · {} {:02}", date.weekday().as_name(), date.day);
        let badge_color = if accent.a == 255 { accent } else { ink };
        cache.draw_text_display(
            pixels,
            w,
            h,
            &today_label,
            x0,
            cur_y + meta_px * 3.7,
            meta_px * 0.92,
            badge_color,
        );
    }

    // Bottom metadata row (NO date stream on portrait mobile to stay uncluttered)
    let lh = meta_px * 1.32;
    let bot_y1 = y1 - lh;
    let bot_y2 = y1;
    let bot_rule_y = bot_y1 - meta_px * 1.25;
    draw_rule_line(pixels, w, h, x0, x1, bot_rule_y, rule_color);

    // Optional Swiss typographic wall clock centered in open band between header and footer
    if cfg.calendar.show_clock {
        let header_bottom = cur_y
            + meta_px
                * if cfg.calendar.show_today_highlight {
                    4.4
                } else {
                    2.9
                };
        let band_h = bot_rule_y - header_bottom;
        if band_h > meta_px * 2.2 {
            let mer_color = if accent.a == 255 { accent } else { ink_muted };
            let target_px = (w as f32 * 0.145).clamp(24.0, 260.0);
            let center_y = header_bottom + band_h * 0.5;
            let baseline_y = center_y + target_px * 0.24;
            let fit_px = draw_inline_clock(
                pixels,
                w,
                h,
                cache,
                cfg,
                runtime,
                x0,
                baseline_y,
                target_px,
                usable_w * 0.78,
                ink,
                mer_color,
                0.34,
            );
            if !cfg.calendar.show_today_highlight {
                let sub = format!("{} · {:02}", date.weekday().as_name(), date.day);
                cache.draw_text_display(
                    pixels,
                    w,
                    h,
                    &sub,
                    x0,
                    baseline_y + (fit_px * 0.34).max(meta_px * 1.1),
                    meta_px * 0.88,
                    ink_muted,
                );
            }
        }
    }

    let d_label = format!("{} Days", summary.days_in_month);
    let wk_label = format!("{} Weekends", summary.weekend_count);
    cache.draw_text_display(pixels, w, h, &d_label, x0, bot_y1, meta_px, ink);
    cache.draw_text_display(pixels, w, h, &wk_label, x0, bot_y2, meta_px, ink_muted);

    let issue_w = cache.measure_width_display(&summary.issue, meta_px);
    let yr_label = format!("Begins {}", summary.first_weekday);
    let yr_w = cache.measure_width_display(&yr_label, meta_px * 0.82);
    cache.draw_text_display(
        pixels,
        w,
        h,
        &summary.issue,
        (x1 - issue_w).max(x0),
        bot_y1,
        meta_px,
        ink,
    );
    cache.draw_text_display(
        pixels,
        w,
        h,
        &yr_label,
        (x1 - yr_w).max(x0),
        bot_y2,
        meta_px * 0.82,
        ink_muted,
    );
}

#[allow(clippy::too_many_arguments)]
fn render_foldable_tablet(
    pixels: &mut [u8],
    w: usize,
    h: usize,
    cache: &mut GlyphCache,
    summary: &MonthSummary,
    date: LocalDate,
    cfg: &MatConfig,
    runtime: &RuntimeState,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    usable_w: f32,
    usable_h: f32,
    min_dim: f32,
    ink: RgbaColor,
    ink_muted: RgbaColor,
    rule_color: RgbaColor,
    accent: RgbaColor,
    today_bg: RgbaColor,
    today_fg: RgbaColor,
) {
    let meta_px = (min_dim * 0.026).clamp(12.0, 54.0);
    let lh = meta_px * 1.32;

    cache.draw_text_display(pixels, w, h, &summary.issue, x0, y0 + meta_px, meta_px, ink);
    let (p1, p2) = format_progress_lines(summary, cfg.calendar.progress_mode);
    let prog = format!("{p1} {p2}");
    let pw = cache.measure_width_display(&prog, meta_px * 0.86);
    cache.draw_text_display(
        pixels,
        w,
        h,
        &prog,
        (x1 - pw).max(x0),
        y0 + meta_px,
        meta_px * 0.86,
        ink_muted,
    );
    draw_rule_line(pixels, w, h, x0, x1, y0 + lh * 1.35, rule_color);

    // Upright faint month numeral on the right
    let num_str = format!("{:02}", summary.month);
    let num_px = (min_dim * 0.24).clamp(64.0, 380.0);
    let num_w = cache.measure_width_display(&num_str, num_px);
    cache.draw_text_display(
        pixels,
        w,
        h,
        &num_str,
        (x1 - num_w).max(x0),
        y0 + usable_h * 0.56,
        num_px,
        RgbaColor::new(ink.r, ink.g, ink.b, 56),
    );

    let title_px = fit_font_size(
        cache,
        &summary.month_name,
        (min_dim * 0.13).clamp(24.0, 260.0),
        usable_w * 0.78,
    );
    if cfg.calendar.show_clock {
        let mer_color = if accent.a == 255 { accent } else { ink_muted };
        let clock_px = (min_dim * 0.068).clamp(18.0, 140.0);
        draw_inline_clock(
            pixels,
            w,
            h,
            cache,
            cfg,
            runtime,
            x0,
            y0 + usable_h * 0.255,
            clock_px,
            usable_w * 0.48,
            ink,
            mer_color,
            0.38,
        );
    }
    cache.draw_text_display(
        pixels,
        w,
        h,
        &summary.month_name,
        x0,
        y0 + usable_h * 0.44,
        title_px,
        ink,
    );

    let d_info = format!(
        "{} Days  /  {} Weekends",
        summary.days_in_month, summary.weekend_count
    );
    let b_info = format!(
        "Begins {}  /  Ends {}",
        summary.first_weekday, summary.last_weekday
    );

    if cfg.calendar.show_date_stream_on_tablet {
        cache.draw_text_display(
            pixels,
            w,
            h,
            &d_info,
            x0,
            y0 + usable_h * 0.54,
            meta_px,
            ink,
        );
        cache.draw_text_display(
            pixels,
            w,
            h,
            &b_info,
            x0,
            y0 + usable_h * 0.54 + lh,
            meta_px * 0.9,
            ink_muted,
        );
        let stream_px = (min_dim * 0.018).clamp(10.0, 34.0);
        draw_inline_date_stream(
            pixels,
            w,
            h,
            cache,
            summary,
            date,
            cfg.calendar.show_today_highlight,
            x0,
            y1,
            usable_w,
            stream_px,
            ink,
            ink_muted,
            today_bg,
            today_fg,
        );
    } else {
        if cfg.calendar.show_today_highlight {
            let today_label = format!("Today · {} {:02}", date.weekday().as_name(), date.day);
            let badge_color = if accent.a == 255 { accent } else { ink };
            cache.draw_text_display(
                pixels,
                w,
                h,
                &today_label,
                x0,
                y0 + usable_h * 0.56,
                meta_px * 0.94,
                badge_color,
            );
        }
        draw_rule_line(pixels, w, h, x0, x1, y1 - lh * 2.1, rule_color);
        cache.draw_text_display(pixels, w, h, &d_info, x0, y1 - lh, meta_px, ink);
        cache.draw_text_display(pixels, w, h, &b_info, x0, y1, meta_px * 0.9, ink_muted);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_inline_date_stream(
    pixels: &mut [u8],
    w: usize,
    h: usize,
    cache: &mut GlyphCache,
    summary: &MonthSummary,
    date: LocalDate,
    highlight_today: bool,
    x0: f32,
    bottom_y: f32,
    max_width: f32,
    font_px: f32,
    ink: RgbaColor,
    ink_muted: RgbaColor,
    today_bg: RgbaColor,
    today_fg: RgbaColor,
) {
    let clamped_px = font_px.clamp(8.0, 420.0);
    let days = month_days_list(summary.year, summary.month);
    let tokens: Vec<DateTokenSpan> = days
        .into_iter()
        .map(|(day, wd)| DateTokenSpan {
            day,
            text: format_date_token(day, wd, DateFormat::SlashInline),
            is_today: highlight_today
                && summary.year == date.year
                && summary.month == date.month
                && day == date.day,
        })
        .collect();

    let lines = wrap_date_tokens(&tokens, max_width, |s| {
        cache.measure_width_display(s, clamped_px)
    });
    if lines.is_empty() {
        return;
    }

    let line_h = clamped_px * 1.38;
    let space_w = cache.measure_width_display(" ", clamped_px);
    let start_y = bottom_y - line_h * (lines.len().saturating_sub(1) as f32);

    for (line_idx, line) in lines.iter().enumerate() {
        let mut pen_x = x0;
        let baseline_y = start_y + line_idx as f32 * line_h;
        for (tok_idx, tok) in line.iter().enumerate() {
            let tw = cache.measure_width_display(&tok.text, clamped_px);
            if tok.is_today {
                let pad_x = (clamped_px * 0.24).max(3.0);
                let pad_top = clamped_px * 0.96;
                let pad_bot = clamped_px * 0.28;
                fill_rect_rgba(
                    pixels,
                    w as u32,
                    h as u32,
                    [
                        pen_x - pad_x,
                        baseline_y - pad_top,
                        tw + pad_x * 2.0,
                        pad_top + pad_bot,
                    ],
                    today_bg,
                );
                cache.draw_text_display(
                    pixels, w, h, &tok.text, pen_x, baseline_y, clamped_px, today_fg,
                );
            } else {
                let col = if tok.day % 2 == 1 { ink } else { ink_muted };
                cache
                    .draw_text_display(pixels, w, h, &tok.text, pen_x, baseline_y, clamped_px, col);
            }
            pen_x += tw;
            if tok_idx + 1 < line.len() {
                pen_x += space_w;
            }
        }
    }
}

fn format_progress_lines(summary: &MonthSummary, mode: YearProgressMode) -> (String, String) {
    match mode {
        YearProgressMode::MonthlyRange => (
            format!("{}-{}% of the", summary.start_pct, summary.end_pct),
            "year complete".to_string(),
        ),
        YearProgressMode::LiveExact => (
            format!("{:.1}% of {}", summary.exact_year_pct, summary.year),
            "year complete".to_string(),
        ),
    }
}

fn fit_font_size(cache: &mut GlyphCache, text: &str, desired_px: f32, max_width: f32) -> f32 {
    let clamped = desired_px.clamp(8.0, 420.0);
    let w = cache.measure_width_display(text, clamped);
    if w > max_width && w > 0.0 {
        (clamped * max_width / w).clamp(8.0, 420.0)
    } else {
        clamped
    }
}

fn draw_swiss_grid(
    pixels: &mut [u8],
    w: usize,
    h: usize,
    cols: usize,
    rows: usize,
    color: RgbaColor,
) {
    for c in 1..cols {
        let x = (c * w) / cols;
        draw_vline_alpha(pixels, w, h, x, color);
    }
    for r in 1..rows {
        let y = (r * h) / rows;
        draw_hline_alpha(pixels, w, h, 0, w.saturating_sub(1), y, color);
    }
}

fn draw_horizontal_rules(pixels: &mut [u8], w: usize, h: usize, rows: usize, color: RgbaColor) {
    for r in 1..rows {
        let y = (r * h) / rows;
        draw_hline_alpha(pixels, w, h, 0, w.saturating_sub(1), y, color);
    }
}

fn draw_style1_geometric_shapes(
    pixels: &mut [u8],
    width_px: u32,
    height_px: u32,
    accent: RgbaColor,
    ink: RgbaColor,
    ox: f32,
    oy: f32,
) {
    let Some(mut pixmap) = PixmapMut::from_bytes(pixels, width_px, height_px) else {
        return;
    };
    let w = width_px as f32;
    let h = height_px as f32;
    let min_dim = w.min(h);

    // Oversized cropped circle bleeding off top-right corner
    let mut pb = PathBuilder::new();
    pb.push_circle(w * 0.90 + ox, h * 0.08 + oy, min_dim * 0.34);
    if let Some(path) = pb.finish() {
        let mut paint = Paint::default();
        let shape_col = if accent.a == 255 {
            RgbaColor::new(accent.r, accent.g, accent.b, 215)
        } else {
            RgbaColor::new(ink.r, ink.g, ink.b, 30)
        };
        paint.set_color(shape_col.to_tiny_skia());
        paint.anti_alias = true;
        pixmap.fill_path(
            &path,
            &paint,
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }

    // Large hollow registration arc bleeding off bottom-center
    let mut arc_pb = PathBuilder::new();
    arc_pb.push_circle(w * 0.56 + ox, h * 1.06 + oy, min_dim * 0.44);
    if let Some(path) = arc_pb.finish() {
        let mut stroke_paint = Paint::default();
        stroke_paint.set_color(RgbaColor::new(ink.r, ink.g, ink.b, 24).to_tiny_skia());
        stroke_paint.anti_alias = true;
        let stroke = Stroke {
            width: (min_dim * 0.065).clamp(12.0, 96.0),
            ..Stroke::default()
        };
        pixmap.stroke_path(&path, &stroke_paint, &stroke, Transform::identity(), None);
    }
}

fn fill_rect_rgba(
    pixels: &mut [u8],
    width_px: u32,
    height_px: u32,
    rect_xywh: [f32; 4],
    color: RgbaColor,
) {
    let Some(mut pixmap) = PixmapMut::from_bytes(pixels, width_px, height_px) else {
        return;
    };
    let [x, y, w, h] = rect_xywh;
    let rx = x.max(0.0);
    let ry = y.max(0.0);
    let rw = w.max(0.0).min(width_px as f32 - rx);
    let rh = h.max(0.0).min(height_px as f32 - ry);
    if let Some(rect) = Rect::from_xywh(rx, ry, rw, rh) {
        let mut paint = Paint::default();
        paint.set_color(color.to_tiny_skia());
        pixmap.fill_rect(rect, &paint, Transform::identity(), None);
    }
}

fn draw_rule_line(
    pixels: &mut [u8],
    w: usize,
    h: usize,
    x0: f32,
    x1: f32,
    y: f32,
    color: RgbaColor,
) {
    let py = y.round() as i32;
    if py < 0 || py >= h as i32 {
        return;
    }
    let sx = x0.round().clamp(0.0, w.saturating_sub(1) as f32) as usize;
    let ex = x1.round().clamp(0.0, w.saturating_sub(1) as f32) as usize;
    if sx <= ex {
        draw_hline_alpha(pixels, w, h, sx, ex, py as usize, color);
    }
}

fn draw_hline_alpha(
    pixels: &mut [u8],
    w: usize,
    h: usize,
    x0: usize,
    x1: usize,
    y: usize,
    color: RgbaColor,
) {
    if y >= h || x0 >= w {
        return;
    }
    let end = x1.min(w - 1);
    let row = y * w * 4;
    for x in x0..=end {
        let off = row + x * 4;
        let blended = RgbaColor::blend_over_opaque(
            [pixels[off], pixels[off + 1], pixels[off + 2], 255],
            color,
        );
        pixels[off..off + 4].copy_from_slice(&blended);
    }
}

fn draw_vline_segment_alpha(
    pixels: &mut [u8],
    w: usize,
    h: usize,
    x: f32,
    y0: f32,
    y1: f32,
    color: RgbaColor,
) {
    let px = x.round() as i32;
    if px < 0 || px >= w as i32 {
        return;
    }
    let sy = y0.round().clamp(0.0, h.saturating_sub(1) as f32) as usize;
    let ey = y1.round().clamp(0.0, h.saturating_sub(1) as f32) as usize;
    let stride = w * 4;
    let ux = px as usize;
    for y in sy..=ey {
        let off = y * stride + ux * 4;
        let blended = RgbaColor::blend_over_opaque(
            [pixels[off], pixels[off + 1], pixels[off + 2], 255],
            color,
        );
        pixels[off..off + 4].copy_from_slice(&blended);
    }
}

fn draw_vline_alpha(pixels: &mut [u8], w: usize, h: usize, x: usize, color: RgbaColor) {
    if x >= w {
        return;
    }
    let stride = w * 4;
    for y in 0..h {
        let off = y * stride + x * 4;
        let blended = RgbaColor::blend_over_opaque(
            [pixels[off], pixels[off + 1], pixels[off + 2], 255],
            color,
        );
        pixels[off..off + 4].copy_from_slice(&blended);
    }
}
