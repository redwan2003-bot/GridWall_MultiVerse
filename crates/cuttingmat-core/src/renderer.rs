use std::time::Instant;

use rayon::prelude::*;
use tiny_skia::{LineCap, LineJoin, Paint, PathBuilder, PixmapMut, Stroke, StrokeDash, Transform};

use crate::config::{
    AppMode, GridVariant, MatConfig, MeasurementSystem, PaperGuide, RenderError, RulerPlacement,
    RuntimeState, VisualMode,
};
use crate::geometry::{
    compute_layout, snap_hairline, validate_display, DisplayGeometry, GridLayout,
};
use crate::grain::fill_surface_background;
use crate::hash::{compute_solar_state, compute_state_hash};
use crate::modes::{render_cutting_mat_clock, render_swiss_overlay};
use crate::palette::{resolve_palette, ResolvedPalette, RgbaColor};
use crate::shadow::apply_shadow_pass;
use crate::typography::{render_labels_and_stamp_scaled, GlyphCache};

/// Result of a full deterministic wallpaper render pass.
#[derive(Debug, Clone)]
pub struct RenderOutput {
    pub width_px: u32,
    pub height_px: u32,
    pub rgba_pixels: Vec<u8>,
    pub layout: GridLayout,
    pub state_hash: [u8; 32],
    pub render_time_us: u64,
}

/// Short-circuit decision returned by [`render_if_changed`].
#[derive(Debug, Clone)]
pub enum RenderDecision {
    Unchanged { state_hash: [u8; 32] },
    Rendered(RenderOutput),
}

/// Executes the full cutting-mat render pipeline deterministically.
pub fn render(
    display: &DisplayGeometry,
    config: &MatConfig,
    runtime: &RuntimeState,
) -> Result<RenderOutput, RenderError> {
    let byte_len = validate_display(display)?;
    let cfg = config.clamped();
    let layout = compute_layout(display, &cfg, runtime)?;
    let state_hash = compute_state_hash(display, &cfg, runtime)?;
    render_internal(display, &cfg, runtime, layout, state_hash, byte_len)
}

/// Renders only when the canonical `blake3` effective state hash differs from `last_hash`.
pub fn render_if_changed(
    display: &DisplayGeometry,
    config: &MatConfig,
    runtime: &RuntimeState,
    last_hash: Option<[u8; 32]>,
) -> Result<RenderDecision, RenderError> {
    let byte_len = validate_display(display)?;
    let cfg = config.clamped();
    let state_hash = compute_state_hash(display, &cfg, runtime)?;
    if last_hash == Some(state_hash) {
        return Ok(RenderDecision::Unchanged { state_hash });
    }
    let layout = compute_layout(display, &cfg, runtime)?;
    let out = render_internal(display, &cfg, runtime, layout, state_hash, byte_len)?;
    Ok(RenderDecision::Rendered(out))
}

pub(crate) fn render_cutting_mat_internal(
    display: &DisplayGeometry,
    cfg: &MatConfig,
    runtime: &RuntimeState,
    layout: GridLayout,
    state_hash: [u8; 32],
    byte_len: usize,
) -> Result<RenderOutput, RenderError> {
    render_internal(display, cfg, runtime, layout, state_hash, byte_len)
}

fn render_internal(
    display: &DisplayGeometry,
    cfg: &MatConfig,
    runtime: &RuntimeState,
    layout: GridLayout,
    state_hash: [u8; 32],
    byte_len: usize,
) -> Result<RenderOutput, RenderError> {
    let start = Instant::now();
    let w = display.width_px as usize;
    let h = display.height_px as usize;
    let palette = resolve_palette(cfg.active_palette(runtime.os_dark_mode))?;

    let mut pixels = vec![0u8; byte_len];

    // Layer 1: Seamless surface fill + optional blue-noise micro-grain
    fill_surface_background(&mut pixels, w, h, palette.surface, cfg.grain_opacity);

    match cfg.app_mode {
        AppMode::CuttingMat => {
            let ui_scale = crate::geometry::effective_ui_scale(display, cfg);
            draw_grid_and_ticks(&mut pixels, w, h, &layout, cfg, &palette, ui_scale);
            draw_vector_guides(
                &mut pixels,
                display.width_px,
                display.height_px,
                &layout,
                cfg,
                &palette,
                ui_scale,
            );
            render_labels_and_stamp_scaled(
                &mut pixels,
                w,
                h,
                &layout,
                cfg,
                palette.text,
                ui_scale,
            )?;
            render_cutting_mat_clock(&mut pixels, display, &layout, cfg, runtime, &palette)?;
        }
        AppMode::SwissCalendar => {
            render_swiss_overlay(&mut pixels, display, &layout, cfg, runtime, &palette, false)?;
        }
        AppMode::Hybrid => {
            let ui_scale = crate::geometry::effective_ui_scale(display, cfg);
            draw_grid_and_ticks(&mut pixels, w, h, &layout, cfg, &palette, ui_scale);
            draw_vector_guides(
                &mut pixels,
                display.width_px,
                display.height_px,
                &layout,
                cfg,
                &palette,
                ui_scale,
            );
            render_labels_and_stamp_scaled(
                &mut pixels,
                w,
                h,
                &layout,
                cfg,
                palette.text,
                ui_scale,
            )?;
            render_swiss_overlay(&mut pixels, display, &layout, cfg, runtime, &palette, true)?;
        }
    }

    // Layer 5: Fused directional shadow + ambient solar tint + 8x8 Bayer ordered dithering
    if cfg.visual_mode == VisualMode::FullShadow && cfg.shadow_opacity > 0.0 {
        let solar = compute_solar_state(&cfg.solar_sync, runtime);
        let eff_angle = solar.map_or(cfg.shadow_angle_deg, |s| s.azimuth_deg);
        let eff_warmth = solar.map_or(0.0, |s| s.warmth);
        apply_shadow_pass(
            &mut pixels,
            w,
            h,
            cfg.shadow_profile,
            eff_angle,
            cfg.shadow_softness,
            cfg.shadow_opacity,
            palette.shadow_tint,
            eff_warmth,
        );
    }

    // Layer 6: Optional high-contrast diagnostic overlay (drawn unshaded for accuracy)
    if cfg.debug_overlay {
        draw_debug_overlay(&mut pixels, display, &layout, cfg)?;
    }

    let render_time_us = start.elapsed().as_micros() as u64;
    Ok(RenderOutput {
        width_px: display.width_px,
        height_px: display.height_px,
        rgba_pixels: pixels,
        layout,
        state_hash,
        render_time_us,
    })
}

fn draw_grid_and_ticks(
    pixels: &mut [u8],
    w: usize,
    h: usize,
    layout: &GridLayout,
    cfg: &MatConfig,
    palette: &ResolvedPalette,
    ui_scale: f32,
) {
    let gx = layout.grid_rect.x as f64;
    let gy = layout.grid_rect.y as f64;
    let gw = layout.grid_rect.width as usize;
    let gh = layout.grid_rect.height as usize;
    let x0 = layout.grid_rect.x as usize;
    let y0 = layout.grid_rect.y as usize;
    let x1 = (x0 + gw).min(w.saturating_sub(1));
    let y1 = (y0 + gh).min(h.saturating_sub(1));

    match cfg.grid_variant {
        GridVariant::Lines => {
            if w == 0 || h == 0 || y0 > y1 || y1 >= h {
                return;
            }
            let mut minor_xs = Vec::with_capacity(layout.cols as usize);
            for c in 0..layout.cols {
                let mx = snap_hairline(gx + (c as f64 + 0.5) * layout.cell_px_x_f64).floor() as i64;
                if mx > x0 as i64 && mx < x1 as i64 {
                    minor_xs.push(mx as usize);
                }
            }
            let mut major_xs = Vec::with_capacity(layout.cols as usize);
            for c in 1..layout.cols {
                let px = snap_hairline(gx + c as f64 * layout.cell_px_x_f64).floor() as i64;
                if px > x0 as i64 && px < x1 as i64 {
                    major_xs.push(px as usize);
                }
            }
            let span_h = y1 - y0 + 1;
            let mut minor_y_flags = vec![false; span_h];
            for r in 0..layout.rows {
                let my = snap_hairline(gy + (r as f64 + 0.5) * layout.cell_px_y_f64).floor() as i64;
                if my > y0 as i64 && my < y1 as i64 {
                    minor_y_flags[my as usize - y0] = true;
                }
            }
            let mut major_y_flags = vec![false; span_h];
            for r in 1..layout.rows {
                let py = snap_hairline(gy + r as f64 * layout.cell_px_y_f64).floor() as i64;
                if py > y0 as i64 && py < y1 as i64 {
                    major_y_flags[py as usize - y0] = true;
                }
            }

            let row_bytes = w * 4;
            let end_x = x1.min(w - 1);
            let minor = palette.minor;
            let major = palette.major;

            // Preserve exact per-pixel blend order from vertical/horizontal passes in parallel.
            pixels[y0 * row_bytes..(y1 + 1) * row_bytes]
                .par_chunks_exact_mut(row_bytes)
                .enumerate()
                .for_each(|(ry, row)| {
                    for &mx in &minor_xs {
                        blend_row_pixel(row, mx, minor);
                    }
                    if minor_y_flags[ry] && x0 <= end_x {
                        blend_row_span(row, x0, end_x, minor);
                    }
                    for &px in &major_xs {
                        blend_row_pixel(row, px, major);
                    }
                    if major_y_flags[ry] && x0 <= end_x {
                        blend_row_span(row, x0, end_x, major);
                    }
                });
        }
        GridVariant::Crosshairs => {
            let arm = ((layout.cell_px_x.min(layout.cell_px_y)) / 7).clamp(3, 8) as usize;
            for r in 0..=layout.rows {
                let py = snap_hairline(gy + r as f64 * layout.cell_px_y_f64).floor() as usize;
                if py >= h {
                    continue;
                }
                for c in 0..=layout.cols {
                    let px = snap_hairline(gx + c as f64 * layout.cell_px_x_f64).floor() as usize;
                    if px >= w {
                        continue;
                    }
                    let sx = px.saturating_sub(arm).max(x0);
                    let ex = px.saturating_add(arm).min(x1);
                    let sy = py.saturating_sub(arm).max(y0);
                    let ey = py.saturating_add(arm).min(y1);
                    blend_hline(pixels, w, h, sx, ex, py, palette.major);
                    blend_vline(pixels, w, h, px, sy, ey, palette.major);
                }
            }
            // Subtle minor intersection dots
            for r in 0..layout.rows {
                let my =
                    snap_hairline(gy + (r as f64 + 0.5) * layout.cell_px_y_f64).floor() as usize;
                for c in 0..layout.cols {
                    let mx = snap_hairline(gx + (c as f64 + 0.5) * layout.cell_px_x_f64).floor()
                        as usize;
                    blend_pixel(pixels, w, h, mx, my, palette.minor);
                }
            }
        }
        GridVariant::Dots => {
            let large_dots = layout.cell_px_x.min(layout.cell_px_y) >= 48;
            for r in 0..=layout.rows {
                let py = snap_hairline(gy + r as f64 * layout.cell_px_y_f64).floor() as usize;
                for c in 0..=layout.cols {
                    let px = snap_hairline(gx + c as f64 * layout.cell_px_x_f64).floor() as usize;
                    blend_pixel(pixels, w, h, px, py, palette.major);
                    if large_dots {
                        if px + 1 < w {
                            blend_pixel(pixels, w, h, px + 1, py, palette.major);
                        }
                        if py + 1 < h {
                            blend_pixel(pixels, w, h, px, py + 1, palette.major);
                        }
                        if px + 1 < w && py + 1 < h {
                            blend_pixel(pixels, w, h, px + 1, py + 1, palette.major);
                        }
                    }
                }
            }
            for r in 0..layout.rows {
                let my =
                    snap_hairline(gy + (r as f64 + 0.5) * layout.cell_px_y_f64).floor() as usize;
                for c in 0..layout.cols {
                    let mx = snap_hairline(gx + (c as f64 + 0.5) * layout.cell_px_x_f64).floor()
                        as usize;
                    blend_pixel(pixels, w, h, mx, my, palette.minor);
                }
            }
        }
    }

    // Edge micro-ticks inside mat perimeter
    let scaled = ui_scale > 1.0001;
    if cfg.show_micro_ticks && cfg.ruler_placement != RulerPlacement::None {
        let subdivs: u32 = match cfg.measurement_system {
            MeasurementSystem::Metric => {
                let threshold = if scaled { 36.0 * ui_scale as f64 } else { 36.0 };
                if layout.cell_px_x_f64 >= threshold {
                    10
                } else {
                    4
                }
            }
            MeasurementSystem::Imperial => {
                let threshold = if scaled { 48.0 * ui_scale as f64 } else { 48.0 };
                if layout.cell_px_x_f64 >= threshold {
                    8
                } else {
                    4
                }
            }
        };
        let draw_all = cfg.ruler_placement == RulerPlacement::AllFour;
        let max_tick = (layout.cell_px_x.min(layout.cell_px_y) as usize / 3).max(4);
        let scale_tick = |base: usize| {
            if scaled {
                ((base as f32 * ui_scale).round() as usize).min(max_tick)
            } else {
                base
            }
        };

        for c in 0..layout.cols {
            for s in 1..subdivs {
                let base_tick = if s * 2 == subdivs {
                    8usize
                } else if subdivs == 8 && s % 2 == 0 {
                    6
                } else {
                    4
                };
                let tick_len = scale_tick(base_tick);
                let tx = snap_hairline(
                    gx + (c as f64 + s as f64 / subdivs as f64) * layout.cell_px_x_f64,
                )
                .floor() as usize;
                if tx <= x0 || tx >= x1 {
                    continue;
                }
                let ty_end = (y0 + tick_len).min(y1);
                blend_vline(pixels, w, h, tx, y0, ty_end, palette.border);
                if draw_all {
                    let by_start = y1.saturating_sub(tick_len).max(y0);
                    blend_vline(pixels, w, h, tx, by_start, y1, palette.border);
                }
            }
        }

        for r in 0..layout.rows {
            for s in 1..subdivs {
                let base_tick = if s * 2 == subdivs {
                    8usize
                } else if subdivs == 8 && s % 2 == 0 {
                    6
                } else {
                    4
                };
                let tick_len = scale_tick(base_tick);
                let ty = snap_hairline(
                    gy + (r as f64 + s as f64 / subdivs as f64) * layout.cell_px_y_f64,
                )
                .floor() as usize;
                if ty <= y0 || ty >= y1 {
                    continue;
                }
                let tx_end = (x0 + tick_len).min(x1);
                blend_hline(pixels, w, h, x0, tx_end, ty, palette.border);
                if draw_all {
                    let rx_start = x1.saturating_sub(tick_len).max(x0);
                    blend_hline(pixels, w, h, rx_start, x1, ty, palette.border);
                }
            }
        }
    }

    // 2px integer-aligned outer border frame straddling `grid_rect` edges (`[coord - 1, coord]`)
    let bx0 = x0.saturating_sub(1);
    let by0 = y0.saturating_sub(1);
    let bx1_in = (x0 + gw).saturating_sub(1).min(w.saturating_sub(1));
    let bx1 = (x0 + gw).min(w.saturating_sub(1));
    let by1_in = (y0 + gh).saturating_sub(1).min(h.saturating_sub(1));
    let by1 = (y0 + gh).min(h.saturating_sub(1));

    blend_hline(pixels, w, h, bx0, bx1, by0, palette.border);
    blend_hline(pixels, w, h, bx0, bx1, y0, palette.border);
    blend_hline(pixels, w, h, bx0, bx1, by1_in, palette.border);
    blend_hline(pixels, w, h, bx0, bx1, by1, palette.border);

    blend_vline(pixels, w, h, bx0, by0, by1, palette.border);
    blend_vline(pixels, w, h, x0, by0, by1, palette.border);
    blend_vline(pixels, w, h, bx1_in, by0, by1, palette.border);
    blend_vline(pixels, w, h, bx1, by0, by1, palette.border);

    // Subtle corner L-bracket registration marks outside the grid border
    let min_corner_margin = if scaled {
        (12.0 * ui_scale).round() as usize
    } else {
        12
    };
    if x0 >= min_corner_margin
        && y0 >= min_corner_margin
        && bx1 + min_corner_margin < w
        && by1 + min_corner_margin < h
    {
        let len = if scaled {
            (8.0 * ui_scale).round() as usize
        } else {
            8
        };
        let off = if scaled {
            (6.0 * ui_scale).round() as usize
        } else {
            6
        };
        let mark = RgbaColor::new(palette.border.r, palette.border.g, palette.border.b, 150);
        // Top-left
        blend_hline(pixels, w, h, bx0 - off, bx0 - off + len, by0 - off, mark);
        blend_vline(pixels, w, h, bx0 - off, by0 - off, by0 - off + len, mark);
        // Top-right
        blend_hline(pixels, w, h, bx1 + off - len, bx1 + off, by0 - off, mark);
        blend_vline(pixels, w, h, bx1 + off, by0 - off, by0 - off + len, mark);
        // Bottom-left
        blend_hline(pixels, w, h, bx0 - off, bx0 - off + len, by1 + off, mark);
        blend_vline(pixels, w, h, bx0 - off, by1 + off - len, by1 + off, mark);
        // Bottom-right
        blend_hline(pixels, w, h, bx1 + off - len, bx1 + off, by1 + off, mark);
        blend_vline(pixels, w, h, bx1 + off, by1 + off - len, by1 + off, mark);
    }
}

fn draw_vector_guides(
    pixels: &mut [u8],
    width_px: u32,
    height_px: u32,
    layout: &GridLayout,
    cfg: &MatConfig,
    palette: &ResolvedPalette,
    ui_scale: f32,
) {
    let any_guides =
        cfg.show_angle_guides || cfg.show_center_crosshair || !cfg.paper_guides.is_empty();
    if !any_guides || layout.grid_rect.width < 16 || layout.grid_rect.height < 16 {
        return;
    }

    let Some(mut pixmap) = PixmapMut::from_bytes(pixels, width_px, height_px) else {
        return;
    };

    let gx = layout.grid_rect.x as f32;
    let gy = layout.grid_rect.y as f32;
    let gw = layout.grid_rect.width as f32;
    let gh = layout.grid_rect.height as f32;
    let g_right = gx + gw;
    let g_bottom = gy + gh;
    let cx = gx + gw * 0.5;
    let cy = gy + gh * 0.5;

    let mut guide_paint = Paint::default();
    guide_paint.set_color(palette.guide.to_tiny_skia());
    guide_paint.anti_alias = true;

    let bounds = [gx, gy, g_right, g_bottom];

    // 30° / 45° / 60° angle rays analytically clipped strictly inside `grid_rect`
    let scaled = ui_scale > 1.0001;
    let guide_w = if scaled {
        (0.75 * ui_scale).clamp(1.0, 2.25)
    } else {
        1.0
    };
    let guide_dash = if scaled {
        vec![6.0 * ui_scale, 6.0 * ui_scale]
    } else {
        vec![6.0, 6.0]
    };
    if cfg.show_angle_guides {
        let ray_len = (gw * gw + gh * gh).sqrt() * 1.1;
        let mut pb = PathBuilder::new();
        for deg in [30.0f32, 45.0, 60.0] {
            let rad = deg.to_radians();
            let dx = rad.cos() * ray_len;
            let dy = rad.sin() * ray_len;
            // From bottom-left corner up-right
            if let Some((ax, ay, bx, by)) =
                clip_segment_to_rect(gx, g_bottom, gx + dx, g_bottom - dy, bounds)
            {
                pb.move_to(ax, ay);
                pb.line_to(bx, by);
            }
            // From bottom-right corner up-left
            if let Some((ax, ay, bx, by)) =
                clip_segment_to_rect(g_right, g_bottom, g_right - dx, g_bottom - dy, bounds)
            {
                pb.move_to(ax, ay);
                pb.line_to(bx, by);
            }
        }
        if let Some(path) = pb.finish() {
            let stroke = Stroke {
                width: guide_w,
                dash: StrokeDash::new(guide_dash, 0.0),
                line_cap: LineCap::Butt,
                line_join: LineJoin::Miter,
                ..Stroke::default()
            };
            pixmap.stroke_path(&path, &guide_paint, &stroke, Transform::identity(), None);
        }
    }

    // Dashed paper / aspect frame guides centered on `grid_rect` (clipped to grid bounds)
    if !cfg.paper_guides.is_empty() {
        let dash = StrokeDash::new(
            if scaled {
                vec![8.0 * ui_scale, 5.0 * ui_scale]
            } else {
                vec![8.0, 5.0]
            },
            0.0,
        );
        let stroke = Stroke {
            width: if scaled {
                (0.85 * ui_scale).clamp(1.25, 2.5)
            } else {
                1.25
            },
            dash,
            ..Stroke::default()
        };
        let landscape = gw >= gh;
        for guide in &cfg.paper_guides {
            let (pw, ph) = match guide {
                PaperGuide::A4 => paper_px(210.0, 297.0, layout.px_per_mm, landscape),
                PaperGuide::A5 => paper_px(148.0, 210.0, layout.px_per_mm, landscape),
                PaperGuide::A6 => paper_px(105.0, 148.0, layout.px_per_mm, landscape),
                PaperGuide::UsLetter => paper_px(215.9, 279.4, layout.px_per_mm, landscape),
                PaperGuide::Frame16x9 => fit_aspect(gw * 0.72, gh * 0.72, 16.0 / 9.0),
                PaperGuide::Frame4x3 => fit_aspect(gw * 0.72, gh * 0.72, 4.0 / 3.0),
            };
            let rx0 = cx - pw * 0.5;
            let ry0 = cy - ph * 0.5;
            let rx1 = cx + pw * 0.5;
            let ry1 = cy + ph * 0.5;
            let edges = [
                (rx0, ry0, rx1, ry0),
                (rx1, ry0, rx1, ry1),
                (rx1, ry1, rx0, ry1),
                (rx0, ry1, rx0, ry0),
            ];
            let mut pb = PathBuilder::new();
            let mut drew = false;
            for (x0, y0, x1, y1) in edges {
                if let Some((ax, ay, bx, by)) = clip_segment_to_rect(x0, y0, x1, y1, bounds) {
                    pb.move_to(ax, ay);
                    pb.line_to(bx, by);
                    drew = true;
                }
            }
            if drew {
                if let Some(path) = pb.finish() {
                    pixmap.stroke_path(&path, &guide_paint, &stroke, Transform::identity(), None);
                }
            }
        }
    }

    // Precision center crosshair + concentric ring
    if cfg.show_center_crosshair {
        let radius = (layout.cell_px_x.min(layout.cell_px_y) as f32 * 0.35).clamp(8.0, 26.0);
        let arm = (radius * 1.65).min(gw * 0.48).min(gh * 0.48);
        let mut pb = PathBuilder::new();
        if radius * 2.1 < gw && radius * 2.1 < gh {
            pb.push_circle(cx, cy, radius);
        }
        pb.move_to(cx - arm, cy);
        pb.line_to(cx + arm, cy);
        pb.move_to(cx, cy - arm);
        pb.line_to(cx, cy + arm);
        if let Some(path) = pb.finish() {
            let mut center_paint = Paint::default();
            center_paint.set_color(palette.border.to_tiny_skia());
            center_paint.anti_alias = true;
            let stroke = Stroke {
                width: if scaled {
                    (0.85 * ui_scale).clamp(1.25, 2.5)
                } else {
                    1.25
                },
                ..Stroke::default()
            };
            pixmap.stroke_path(&path, &center_paint, &stroke, Transform::identity(), None);
        }
    }
}

/// Clips a line segment strictly to the axis-aligned box `[xmin, ymin, xmax, ymax]`
/// via Liang-Barsky parametric clipping.
fn clip_segment_to_rect(
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    bounds: [f32; 4],
) -> Option<(f32, f32, f32, f32)> {
    let [xmin, ymin, xmax, ymax] = bounds;
    let dx = x1 - x0;
    let dy = y1 - y0;
    let mut t0 = 0.0f32;
    let mut t1 = 1.0f32;

    for (p, q) in [
        (-dx, x0 - xmin),
        (dx, xmax - x0),
        (-dy, y0 - ymin),
        (dy, ymax - y0),
    ] {
        if p == 0.0 {
            if q < 0.0 {
                return None;
            }
        } else {
            let r = q / p;
            if p < 0.0 {
                if r > t1 {
                    return None;
                }
                if r > t0 {
                    t0 = r;
                }
            } else {
                if r < t0 {
                    return None;
                }
                if r < t1 {
                    t1 = r;
                }
            }
        }
    }
    Some((x0 + t0 * dx, y0 + t0 * dy, x0 + t1 * dx, y0 + t1 * dy))
}

fn paper_px(short_mm: f64, long_mm: f64, px_per_mm: f64, landscape: bool) -> (f32, f32) {
    let (w_mm, h_mm) = if landscape {
        (long_mm, short_mm)
    } else {
        (short_mm, long_mm)
    };
    ((w_mm * px_per_mm) as f32, (h_mm * px_per_mm) as f32)
}

fn fit_aspect(max_w: f32, max_h: f32, aspect: f32) -> (f32, f32) {
    if max_w / max_h.max(1.0) > aspect {
        (max_h * aspect, max_h)
    } else {
        (max_w, max_w / aspect)
    }
}

fn draw_debug_overlay(
    pixels: &mut [u8],
    display: &DisplayGeometry,
    layout: &GridLayout,
    cfg: &MatConfig,
) -> Result<(), RenderError> {
    let w = display.width_px as usize;
    let h = display.height_px as usize;
    let magenta = RgbaColor::rgb(0xFF, 0x00, 0xFF);
    let cyan = RgbaColor::rgb(0x00, 0xFF, 0xFF);

    // Safe-area box (`usable_rect`) in 2px magenta
    let ux0 = layout.usable_rect.x as usize;
    let uy0 = layout.usable_rect.y as usize;
    let ux1 = (ux0 + layout.usable_rect.width as usize).min(w.saturating_sub(1));
    let uy1 = (uy0 + layout.usable_rect.height as usize).min(h.saturating_sub(1));
    for t in 0..2 {
        blend_hline(pixels, w, h, ux0, ux1, (uy0 + t).min(h - 1), magenta);
        blend_hline(pixels, w, h, ux0, ux1, uy1.saturating_sub(t), magenta);
        blend_vline(pixels, w, h, (ux0 + t).min(w - 1), uy0, uy1, magenta);
        blend_vline(pixels, w, h, ux1.saturating_sub(t), uy0, uy1, magenta);
    }

    // Cyan 10 cm physical calibration bar (100 mm)
    let bar_px = ((100.0 * layout.px_per_mm).round() as usize).clamp(
        16,
        layout.grid_rect.width.saturating_sub(32).max(16) as usize,
    );
    let bx0 = layout.grid_rect.x as usize + 16;
    let bx1 = (bx0 + bar_px).min(w.saturating_sub(1));
    let by = layout.grid_rect.y as usize + 28.min(h.saturating_sub(1));
    if by + 8 < h && bx1 > bx0 {
        blend_hline(pixels, w, h, bx0, bx1, by, cyan);
        blend_hline(pixels, w, h, bx0, bx1, by + 1, cyan);
        blend_vline(pixels, w, h, bx0, by.saturating_sub(6), by + 7, cyan);
        blend_vline(pixels, w, h, bx1, by.saturating_sub(6), by + 7, cyan);
    }

    // Corner pixel-alignment loupe targets
    let gx0 = layout.grid_rect.x as usize;
    let gy0 = layout.grid_rect.y as usize;
    let gx1 = (gx0 + layout.grid_rect.width as usize).min(w.saturating_sub(1));
    let gy1 = (gy0 + layout.grid_rect.height as usize).min(h.saturating_sub(1));
    for &(cx, cy) in &[(gx0, gy0), (gx1, gy0), (gx0, gy1), (gx1, gy1)] {
        let sx = cx.saturating_sub(6);
        let ex = cx.saturating_add(6).min(w.saturating_sub(1));
        let sy = cy.saturating_sub(6);
        let ey = cy.saturating_add(6).min(h.saturating_sub(1));
        blend_hline(pixels, w, h, sx, ex, cy, cyan);
        blend_vline(pixels, w, h, cx, sy, ey, cyan);
    }

    let mut cache = GlyphCache::new()?;
    let ppi = layout.px_per_mm * 25.4;
    let line1 = format!(
        "ID:{} {}x{} @{}x | {:?} {:.1} PPI",
        display.anonymized_id(),
        display.width_px,
        display.height_px,
        display.scale_factor,
        layout.edid_status,
        ppi
    );
    let line2 = format!(
        "CELL:{}x{} ({}x{}) | SHIFT:({},{}) | MODE:{:?}",
        layout.cell_px_x,
        layout.cell_px_y,
        layout.cols,
        layout.rows,
        layout.oled_shift_x,
        layout.oled_shift_y,
        cfg.visual_mode
    );
    let tx = (bx0 as f32).min((w as f32 - 10.0).max(2.0));
    let ty1 = (by + 24).min(h.saturating_sub(4)) as f32;
    let ty2 = (by + 39).min(h.saturating_sub(4)) as f32;
    cache.draw_text(
        pixels,
        w,
        h,
        "10 cm",
        tx,
        by.saturating_sub(9) as f32,
        11.0,
        cyan,
    );
    cache.draw_text(pixels, w, h, &line1, tx, ty1, 11.0, cyan);
    cache.draw_text(pixels, w, h, &line2, tx, ty2, 11.0, magenta);
    Ok(())
}

#[inline]
fn blend_row_pixel(row: &mut [u8], x: usize, color: RgbaColor) {
    let off = x * 4;
    if color.a == 255 {
        row[off..off + 4].copy_from_slice(&[color.r, color.g, color.b, 255]);
    } else {
        let blended =
            RgbaColor::blend_over_opaque([row[off], row[off + 1], row[off + 2], 255], color);
        row[off..off + 4].copy_from_slice(&blended);
    }
}

#[inline]
fn blend_row_span(row: &mut [u8], x0: usize, x1: usize, color: RgbaColor) {
    if color.a == 255 {
        let px = [color.r, color.g, color.b, 255];
        for chunk in row[x0 * 4..(x1 + 1) * 4].chunks_exact_mut(4) {
            chunk.copy_from_slice(&px);
        }
    } else {
        for chunk in row[x0 * 4..(x1 + 1) * 4].chunks_exact_mut(4) {
            let blended = RgbaColor::blend_over_opaque([chunk[0], chunk[1], chunk[2], 255], color);
            chunk.copy_from_slice(&blended);
        }
    }
}

#[inline]
fn blend_pixel(pixels: &mut [u8], w: usize, h: usize, x: usize, y: usize, color: RgbaColor) {
    if x >= w || y >= h {
        return;
    }
    let off = (y * w + x) * 4;
    let blended =
        RgbaColor::blend_over_opaque([pixels[off], pixels[off + 1], pixels[off + 2], 255], color);
    pixels[off..off + 4].copy_from_slice(&blended);
}

#[inline]
fn blend_hline(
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
    if x0 > end {
        return;
    }
    let row = y * w * 4;
    if color.a == 255 {
        let px = [color.r, color.g, color.b, 255];
        for x in x0..=end {
            pixels[row + x * 4..row + x * 4 + 4].copy_from_slice(&px);
        }
    } else {
        for x in x0..=end {
            let off = row + x * 4;
            let blended = RgbaColor::blend_over_opaque(
                [pixels[off], pixels[off + 1], pixels[off + 2], 255],
                color,
            );
            pixels[off..off + 4].copy_from_slice(&blended);
        }
    }
}

#[inline]
fn blend_vline(
    pixels: &mut [u8],
    w: usize,
    h: usize,
    x: usize,
    y0: usize,
    y1: usize,
    color: RgbaColor,
) {
    if x >= w || y0 >= h {
        return;
    }
    let end = y1.min(h - 1);
    if y0 > end {
        return;
    }
    let stride = w * 4;
    if color.a == 255 {
        let px = [color.r, color.g, color.b, 255];
        for y in y0..=end {
            let off = y * stride + x * 4;
            pixels[off..off + 4].copy_from_slice(&px);
        }
    } else {
        for y in y0..=end {
            let off = y * stride + x * 4;
            let blended = RgbaColor::blend_over_opaque(
                [pixels[off], pixels[off + 1], pixels[off + 2], 255],
                color,
            );
            pixels[off..off + 4].copy_from_slice(&blended);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::ShadowProfile;
    use crate::palette::PaletteId;

    #[test]
    fn hairline_grid_lines_have_zero_adjacent_bleed_on_flat_canvas() -> Result<(), RenderError> {
        let d = DisplayGeometry::new("DP-1", 640, 480);
        let mut cfg = MatConfig {
            visual_mode: VisualMode::Flat,
            grain_opacity: 0.0,
            palette: PaletteId::ClassicCraftGreen,
            target_cell_px: 64,
            grid_variant: GridVariant::Lines,
            show_angle_guides: false,
            show_center_crosshair: false,
            show_micro_ticks: false,
            ruler_placement: RulerPlacement::None,
            user_padding_px: 0,
            ..MatConfig::default()
        };
        cfg.oled_shift.enabled = false;
        let out = render(&d, &cfg, &RuntimeState::default())?;
        let pal = resolve_palette(&PaletteId::ClassicCraftGreen)?;

        // Inspect interior row y=100 across the first vertical minor line at gx + 32.
        let minor_x = out.layout.grid_rect.x as usize + 32;
        let major_x = out.layout.grid_rect.x as usize + 64;
        let y = out.layout.grid_rect.y as usize + 100;
        let px = |x: usize| {
            let off = (y * 640 + x) * 4;
            RgbaColor::rgb(
                out.rgba_pixels[off],
                out.rgba_pixels[off + 1],
                out.rgba_pixels[off + 2],
            )
        };

        assert_eq!(px(minor_x), pal.minor);
        assert_eq!(px(minor_x - 1), pal.surface);
        assert_eq!(px(minor_x + 1), pal.surface);

        assert_eq!(px(major_x), pal.major);
        assert_eq!(px(major_x - 1), pal.surface);
        assert_eq!(px(major_x + 1), pal.surface);
        Ok(())
    }

    #[test]
    fn render_if_changed_short_circuits_on_matching_hash() -> Result<(), RenderError> {
        let d = DisplayGeometry::new("DP-1", 320, 240);
        let cfg = MatConfig::default();
        let rt = RuntimeState::default();
        let first = render_if_changed(&d, &cfg, &rt, None)?;
        let hash = match first {
            RenderDecision::Rendered(out) => out.state_hash,
            RenderDecision::Unchanged { .. } => {
                return Err(RenderError::ConfigParse("expected Rendered".into()));
            }
        };
        let second = render_if_changed(&d, &cfg, &rt, Some(hash))?;
        assert!(matches!(second, RenderDecision::Unchanged { state_hash } if state_hash == hash));
        Ok(())
    }

    #[test]
    fn dpi_aware_chrome_scales_gutter_without_altering_default_hash() -> Result<(), RenderError> {
        let mut d = DisplayGeometry::new("ANDROID-OLED", 1080, 2400);
        d.scale_factor = 3.0;
        let rt = RuntimeState::default();

        let default_cfg = MatConfig::default();
        let default_out = render(&d, &default_cfg, &rt)?;
        assert_eq!(
            default_out.layout.margin_left
                - (default_out.layout.usable_rect.width - default_out.layout.grid_rect.width) / 2,
            0
        );
        assert!(default_out.layout.mat_rect.x - default_out.layout.usable_rect.x == 28);

        let scaled_cfg = MatConfig {
            dpi_aware_chrome: true,
            ..MatConfig::default()
        };
        let scaled_out = render(&d, &scaled_cfg, &rt)?;
        let scaled_gutter = scaled_out.layout.mat_rect.x - scaled_out.layout.usable_rect.x;
        assert!(
            scaled_gutter > 28,
            "expected scaled gutter > 28, got {scaled_gutter}"
        );
        assert_ne!(default_out.state_hash, scaled_out.state_hash);
        Ok(())
    }

    #[test]
    fn renders_all_variants_and_debug_overlay_cleanly() {
        let d = DisplayGeometry::new("eDP-1", 800, 600);
        for variant in [
            GridVariant::Lines,
            GridVariant::Crosshairs,
            GridVariant::Dots,
        ] {
            let cfg = MatConfig {
                grid_variant: variant,
                visual_mode: VisualMode::FullShadow,
                shadow_profile: ShadowProfile::BotanicalCanopy,
                paper_guides: vec![PaperGuide::A4, PaperGuide::Frame16x9],
                corner_stamp: Some("STUDIO-MAT 01".into()),
                debug_overlay: true,
                ..MatConfig::default()
            };
            let out = render(&d, &cfg, &RuntimeState::default());
            assert!(out.is_ok(), "variant {variant:?} failed");
        }
    }

    #[test]
    #[ignore = "performance benchmark — run with --release -- --ignored --nocapture"]
    fn bench_4k_budgets() -> Result<(), RenderError> {
        let d = DisplayGeometry::new("4K-MON", 3840, 2160);
        let rt = RuntimeState::default();

        let flat_cfg = MatConfig {
            visual_mode: VisualMode::Flat,
            ..MatConfig::default()
        };
        // Warm OnceLock caches & rayon threadpool before steady-state measurement
        let cold_out = render(&d, &flat_cfg, &rt)?;
        println!(
            "4K Flat (cold): {:.2} ms",
            cold_out.render_time_us as f64 / 1000.0
        );
        let flat_out = render(&d, &flat_cfg, &rt)?;
        println!(
            "4K Flat (warm): {:.2} ms",
            flat_out.render_time_us as f64 / 1000.0
        );

        for profile in [
            ShadowProfile::WindowBlinds,
            ShadowProfile::BotanicalCanopy,
            ShadowProfile::StudioVignette,
        ] {
            let sh_cfg = MatConfig {
                visual_mode: VisualMode::FullShadow,
                shadow_profile: profile,
                ..MatConfig::default()
            };
            let out = render(&d, &sh_cfg, &rt)?;
            let ms = out.render_time_us as f64 / 1000.0;
            println!("4K FullShadow ({profile:?}): {ms:.2} ms");
        }

        let t0 = Instant::now();
        for _ in 0..1000 {
            let _ = compute_state_hash(&d, &flat_cfg, &rt)?;
        }
        let hash_ms = t0.elapsed().as_secs_f64() * 1000.0 / 1000.0;
        println!("blake3 state hash avg: {hash_ms:.5} ms");
        Ok(())
    }
}
