pub mod wrap;

use std::collections::HashMap;
use std::sync::OnceLock;

use ab_glyph::{Font, FontArc, PxScale, ScaleFont};

use crate::config::{MatConfig, RenderError, RulerPlacement};
use crate::geometry::GridLayout;
use crate::palette::RgbaColor;

pub use wrap::{wrap_date_tokens, DateTokenSpan};

const JETBRAINS_MONO_BYTES: &[u8] = include_bytes!("../../assets/fonts/JetBrainsMono-Regular.ttf");

const RULER_STEPS: [u32; 6] = [1, 2, 5, 10, 20, 50];

struct CachedGlyph {
    left: i32,
    top: i32,
    width: usize,
    height: usize,
    advance: f32,
    coverage: Vec<u8>,
}

/// Per-render rasterized glyph coverage cache backed by embedded `JetBrains Mono`.
pub struct GlyphCache {
    font: &'static FontArc,
    glyphs: HashMap<(char, u32), CachedGlyph>,
}

impl GlyphCache {
    /// Initializes a cache using the process-wide embedded `JetBrains Mono` font.
    pub fn new() -> Result<Self, RenderError> {
        Ok(Self {
            font: embedded_font()?,
            glyphs: HashMap::with_capacity(64),
        })
    }

    fn glyph_with_max(&mut self, ch: char, size_px: f32, min_px: f32, max_px: f32) -> &CachedGlyph {
        let key_size = (size_px.clamp(min_px, max_px) * 100.0).round() as u32;
        self.glyphs.entry((ch, key_size)).or_insert_with(|| {
            let scale = PxScale::from(key_size as f32 / 100.0);
            let scaled = self.font.as_scaled(scale);
            let glyph_id = scaled.glyph_id(ch);
            let advance = scaled.h_advance(glyph_id);
            let glyph = glyph_id.with_scale_and_position(scale, ab_glyph::point(0.0, 0.0));
            if let Some(outlined) = self.font.outline_glyph(glyph) {
                let bounds = outlined.px_bounds();
                let w = (bounds.width().ceil().max(0.0)) as usize;
                let h = (bounds.height().ceil().max(0.0)) as usize;
                let mut coverage = vec![0u8; w * h];
                outlined.draw(|x, y, c| {
                    let xi = x as usize;
                    let yi = y as usize;
                    if xi < w && yi < h {
                        coverage[yi * w + xi] = (c.clamp(0.0, 1.0) * 255.0).round() as u8;
                    }
                });
                CachedGlyph {
                    left: bounds.min.x.floor() as i32,
                    top: bounds.min.y.floor() as i32,
                    width: w,
                    height: h,
                    advance,
                    coverage,
                }
            } else {
                CachedGlyph {
                    left: 0,
                    top: 0,
                    width: 0,
                    height: 0,
                    advance,
                    coverage: Vec::new(),
                }
            }
        })
    }

    fn glyph(&mut self, ch: char, size_px: f32) -> &CachedGlyph {
        self.glyph_with_max(ch, size_px, 6.0, 96.0)
    }

    /// Measures horizontal advance width of `text` at `size_px` (Cutting Mat range `6..=96 px`).
    pub fn measure_width(&mut self, text: &str, size_px: f32) -> f32 {
        let mut width = 0.0f32;
        for ch in text.chars() {
            width += self.glyph(ch, size_px).advance;
        }
        width
    }

    /// Measures horizontal advance width of `text` at `size_px` (Swiss display range `8..=420 px`).
    pub fn measure_width_display(&mut self, text: &str, size_px: f32) -> f32 {
        let mut width = 0.0f32;
        for ch in text.chars() {
            width += self.glyph_with_max(ch, size_px, 8.0, 420.0).advance;
        }
        width
    }

    /// Draws `text` with its baseline starting at `(origin_x, baseline_y)` (`6..=96 px`).
    #[allow(clippy::too_many_arguments)]
    pub fn draw_text(
        &mut self,
        pixels: &mut [u8],
        canvas_w: usize,
        canvas_h: usize,
        text: &str,
        origin_x: f32,
        baseline_y: f32,
        size_px: f32,
        color: RgbaColor,
    ) {
        self.draw_text_with_range(
            pixels, canvas_w, canvas_h, text, origin_x, baseline_y, size_px, 6.0, 96.0, color,
        );
    }

    /// Draws display typography clamped strictly to `8.0..=420.0 px` for glyph-cache DoS safety.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_text_display(
        &mut self,
        pixels: &mut [u8],
        canvas_w: usize,
        canvas_h: usize,
        text: &str,
        origin_x: f32,
        baseline_y: f32,
        size_px: f32,
        color: RgbaColor,
    ) {
        self.draw_text_with_range(
            pixels, canvas_w, canvas_h, text, origin_x, baseline_y, size_px, 8.0, 420.0, color,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_text_with_range(
        &mut self,
        pixels: &mut [u8],
        canvas_w: usize,
        canvas_h: usize,
        text: &str,
        origin_x: f32,
        baseline_y: f32,
        size_px: f32,
        min_px: f32,
        max_px: f32,
        color: RgbaColor,
    ) {
        let mut pen_x = origin_x;
        let base_y = baseline_y.round() as i32;
        for ch in text.chars() {
            let g = self.glyph_with_max(ch, size_px, min_px, max_px);
            let gx0 = pen_x.round() as i32 + g.left;
            let gy0 = base_y + g.top;
            let w = g.width;
            let h = g.height;
            if w > 0 && h > 0 {
                let gy_start = (-gy0).max(0) as usize;
                let gy_end = (canvas_h as i32 - gy0).clamp(0, h as i32) as usize;
                let gx_start = (-gx0).max(0) as usize;
                let gx_end = (canvas_w as i32 - gx0).clamp(0, w as i32) as usize;
                for gy in gy_start..gy_end {
                    let py = (gy0 + gy as i32) as usize;
                    let dst_row = py * canvas_w * 4;
                    let src_row = gy * w;
                    for gx in gx_start..gx_end {
                        let cov = g.coverage[src_row + gx];
                        if cov == 0 {
                            continue;
                        }
                        let px = (gx0 + gx as i32) as usize;
                        let alpha = ((cov as u32 * color.a as u32 + 127) / 255) as u8;
                        let off = dst_row + px * 4;
                        let blended = RgbaColor::blend_over_opaque(
                            [pixels[off], pixels[off + 1], pixels[off + 2], 255],
                            RgbaColor::new(color.r, color.g, color.b, alpha),
                        );
                        pixels[off..off + 4].copy_from_slice(&blended);
                    }
                }
            }
            pen_x += g.advance;
        }
    }
}

/// Returns the cached embedded SIL OFL `JetBrains Mono` font handle.
pub fn embedded_font() -> Result<&'static FontArc, RenderError> {
    static FONT: OnceLock<Result<FontArc, String>> = OnceLock::new();
    let res = FONT
        .get_or_init(|| FontArc::try_from_slice(JETBRAINS_MONO_BYTES).map_err(|e| format!("{e}")));
    res.as_ref()
        .map_err(|e| RenderError::FontLoadFailed(e.clone()))
}

/// Selects the smallest adaptive ruler step (`1, 2, 5, 10, 20, 50`) guaranteeing zero overlap.
pub fn pick_ruler_step(cell_px: f64, min_spacing_px: f64) -> u32 {
    for &step in &RULER_STEPS {
        if cell_px * step as f64 >= min_spacing_px {
            return step;
        }
    }
    50
}

/// Renders edge ruler numeric indices and optional sanitized corner stamp.
pub fn render_labels_and_stamp(
    pixels: &mut [u8],
    width: usize,
    height: usize,
    layout: &GridLayout,
    config: &MatConfig,
    text_color: RgbaColor,
) -> Result<(), RenderError> {
    render_labels_and_stamp_scaled(pixels, width, height, layout, config, text_color, 1.0)
}

/// Renders edge ruler numeric indices and optional corner stamp scaled by `ui_scale`.
///
/// When `ui_scale <= 1.0001`, executes the exact baseline pixel layout so default renders
/// remain bit-identical to pinned golden hashes.
pub(crate) fn render_labels_and_stamp_scaled(
    pixels: &mut [u8],
    width: usize,
    height: usize,
    layout: &GridLayout,
    config: &MatConfig,
    text_color: RgbaColor,
    ui_scale: f32,
) -> Result<(), RenderError> {
    let has_rulers = config.ruler_placement != RulerPlacement::None;
    let has_stamp = config.corner_stamp.is_some();
    if !has_rulers && !has_stamp {
        return Ok(());
    }

    let mut cache = GlyphCache::new()?;
    let label_color = RgbaColor::new(text_color.r, text_color.g, text_color.b, 220);
    let scaled = ui_scale > 1.0001;

    let min_margin_y = if scaled {
        (16.0 * ui_scale).round() as u32
    } else {
        18
    };
    let min_margin_x = if scaled {
        (18.0 * ui_scale).round() as u32
    } else {
        20
    };

    if has_rulers && layout.margin_top >= min_margin_y && layout.margin_left >= min_margin_x {
        let font_px = if scaled {
            (10.5 * ui_scale).clamp(11.0, 38.0)
        } else {
            11.0
        };
        let max_col_label = format!("{}", layout.cols);
        let min_x_spacing = (cache.measure_width(&max_col_label, font_px)
            + if scaled { 10.0 * ui_scale } else { 12.0 }) as f64;
        let min_y_spacing = (font_px + if scaled { 8.0 * ui_scale } else { 10.0 }) as f64;

        let step_x = pick_ruler_step(layout.cell_px_x_f64, min_x_spacing);
        let step_y = pick_ruler_step(layout.cell_px_y_f64, min_y_spacing);

        let gx = layout.grid_rect.x as f64;
        let gy = layout.grid_rect.y as f64;
        let gw = layout.grid_rect.width as f64;
        let gh = layout.grid_rect.height as f64;

        let top_gap = if scaled { 8.0 * ui_scale } else { 11.0 };
        let bot_gap = if scaled {
            font_px + 6.0 * ui_scale
        } else {
            19.0
        };
        let side_gap = if scaled { 7.0 * ui_scale } else { 9.0 };

        // Horizontal rulers (top, and bottom for AllFour)
        let mut col = 0u32;
        while col <= layout.cols {
            let label = format!("{col}");
            let lw = cache.measure_width(&label, font_px);
            let cx = (gx + col as f64 * layout.cell_px_x_f64).min(gx + gw);
            let tx = (cx as f32 - lw * 0.5).clamp(2.0, (width as f32 - lw - 2.0).max(2.0));

            let top_y = (gy as f32 - top_gap).max(font_px + 2.0);
            cache.draw_text(
                pixels,
                width,
                height,
                &label,
                tx,
                top_y,
                font_px,
                label_color,
            );

            if config.ruler_placement == RulerPlacement::AllFour
                && layout.margin_bottom >= min_margin_y
            {
                let bot_y = ((gy + gh) as f32 + bot_gap).min(height as f32 - 4.0);
                cache.draw_text(
                    pixels,
                    width,
                    height,
                    &label,
                    tx,
                    bot_y,
                    font_px,
                    label_color,
                );
            }
            col = col.saturating_add(step_x);
        }

        // Vertical rulers (left, and right for AllFour)
        let mut row = 0u32;
        while row <= layout.rows {
            let label = format!("{row}");
            let lw = cache.measure_width(&label, font_px);
            let cy = (gy + row as f64 * layout.cell_px_y_f64).min(gy + gh);
            let base_y = (cy as f32 + font_px * 0.35)
                .clamp(font_px + 2.0, (height as f32 - 4.0).max(font_px + 2.0));

            let left_x = (gx as f32 - side_gap - lw).max(2.0);
            cache.draw_text(
                pixels,
                width,
                height,
                &label,
                left_x,
                base_y,
                font_px,
                label_color,
            );

            if config.ruler_placement == RulerPlacement::AllFour
                && layout.margin_right >= min_margin_x
            {
                let right_x = ((gx + gw) as f32 + side_gap).min((width as f32 - lw - 2.0).max(2.0));
                cache.draw_text(
                    pixels,
                    width,
                    height,
                    &label,
                    right_x,
                    base_y,
                    font_px,
                    label_color,
                );
            }
            row = row.saturating_add(step_y);
        }
    }

    if let Some(stamp) = &config.corner_stamp {
        let base_px = if scaled {
            ((width.min(height) as f32) * 0.016).clamp(10.0 * ui_scale, 15.0 * ui_scale)
        } else {
            ((width.min(height) as f32) * 0.013).clamp(10.0, 16.0)
        };
        let max_w = (layout.grid_rect.width as f32 * 0.45).max(60.0);
        let raw_w = cache.measure_width(stamp, base_px);
        let font_px = if raw_w > max_w && raw_w > 0.0 {
            (base_px * max_w / raw_w).max(8.0)
        } else {
            base_px
        };
        let actual_w = cache.measure_width(stamp, font_px);
        let pad_r = if scaled { 12.0 * ui_scale } else { 14.0 };
        let pad_b = if scaled { 10.0 * ui_scale } else { 12.0 };
        let tx = (layout.grid_rect.x + layout.grid_rect.width) as f32 - actual_w - pad_r;
        let ty = (layout.grid_rect.y + layout.grid_rect.height) as f32 - pad_b;
        if tx >= layout.grid_rect.x as f32 + 4.0 && ty >= layout.grid_rect.y as f32 + font_px {
            let stamp_color = RgbaColor::new(text_color.r, text_color.g, text_color.b, 175);
            cache.draw_text(pixels, width, height, stamp, tx, ty, font_px, stamp_color);
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_font_loads_and_adaptive_step_prevents_overlap() {
        assert!(embedded_font().is_ok());
        assert_eq!(pick_ruler_step(64.0, 32.0), 1);
        assert_eq!(pick_ruler_step(20.0, 32.0), 2);
        assert_eq!(pick_ruler_step(8.0, 32.0), 5);
        assert_eq!(pick_ruler_step(2.0, 50.0), 50);
    }
}
