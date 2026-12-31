//! Pure-Rust centered transparent glassmorphism live-update HUD renderer.
//!
//! Renders either:
//! - a backdrop-blurred frosted glass card composited directly onto a canvas (`composite_glass_hud_centered`)
//! - a standalone transparent RGBA / premultiplied-BGRA popup buffer (`render_glass_hud_rgba` /
//!   `render_glass_hud_premul_bgra`) suitable for Win32 `UpdateLayeredWindow` and frameless `eframe` overlays.

use crate::calendar::locale::sanitize_calendar_label;
use crate::config::{AppMode, MatConfig, RenderError, RuntimeState};
use crate::geometry::DisplayGeometry;
use crate::modes::resolve_calendar_style;
use crate::modes::ResolvedCalendarStyle;
use crate::palette::{palette_accent_color, resolve_palette, PaletteId, RgbaColor};
use crate::typography::GlyphCache;

/// Bounded metadata rendered inside the centered glassmorphism live-update card.
#[derive(Debug, Clone, PartialEq)]
pub struct GlassHudInfo {
    pub title: String,
    pub subtitle: String,
    pub badge: String,
    pub swatch_surface: RgbaColor,
    pub swatch_accent: RgbaColor,
    pub scale_factor: f32,
}

impl GlassHudInfo {
    /// Constructs a sanitized [`GlassHudInfo`] summarizing an applied render configuration.
    pub fn from_config(
        display: &DisplayGeometry,
        cfg: &MatConfig,
        runtime: &RuntimeState,
        render_ms: u64,
    ) -> Result<Self, RenderError> {
        let clamped = cfg.clamped();
        let active_id = clamped.active_palette(runtime.os_dark_mode);
        let resolved = resolve_palette(active_id)?;
        let accent = palette_accent_color(active_id, &resolved);
        let solid_accent = RgbaColor::rgb(accent.r, accent.g, accent.b);

        let palette_label = match active_id {
            PaletteId::ClassicCraftGreen => "Craft Green",
            PaletteId::MatteCharcoal => "Matte Charcoal",
            PaletteId::WarmStudioCream => "Studio Cream",
            PaletteId::DraftingSlateBlue => "Slate Blue",
            PaletteId::TerracottaClay => "Terracotta",
            PaletteId::SwissVermilion => "Swiss Vermilion",
            PaletteId::SwissForestGreen => "Forest Green",
            PaletteId::SwissObsidianAccent => "Obsidian Accent",
            PaletteId::SwissOledBlack => "OLED Black",
            PaletteId::Custom(_) => "Custom Hex",
        };

        let mode_label = match clamped.app_mode {
            AppMode::CuttingMat => "Cutting Mat",
            AppMode::SwissCalendar => "Swiss Calendar",
            AppMode::Hybrid => "Hybrid Mode",
        };

        let detail = match clamped.app_mode {
            AppMode::CuttingMat => format!("{}px grid", clamped.target_cell_px),
            AppMode::SwissCalendar | AppMode::Hybrid => {
                match resolve_calendar_style(
                    clamped.calendar.style,
                    display.width_px,
                    display.height_px,
                ) {
                    ResolvedCalendarStyle::Style1GeometricCrop => "Style 1".to_string(),
                    ResolvedCalendarStyle::Style2EditorialRuled => "Style 2".to_string(),
                    ResolvedCalendarStyle::PortraitMobile => "Portrait".to_string(),
                    ResolvedCalendarStyle::FoldableTablet => "Foldable".to_string(),
                }
            }
        };

        let title = sanitize_label_len(&format!("{mode_label} · {palette_label}"), 40);
        let subtitle = sanitize_label_len(
            &format!(
                "{}x{} · {detail} · {render_ms} ms · 0 old versions",
                display.width_px, display.height_px
            ),
            56,
        );

        Ok(Self {
            title,
            subtitle,
            badge: "GRIDMAT · LIVE UPDATE".to_string(),
            swatch_surface: resolved.surface,
            swatch_accent: if accent.a == 255 {
                solid_accent
            } else {
                resolved.major
            },
            scale_factor: if display.scale_factor.is_finite() {
                display.scale_factor.clamp(1.0, 2.5)
            } else {
                1.0
            },
        })
    }
}

fn sanitize_label_len(input: &str, max_chars: usize) -> String {
    let mut cleaned = String::with_capacity(input.len().min(max_chars * 4));
    for chunk in input.chars() {
        if chunk.is_control()
            || matches!(
                chunk,
                '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{200E}' | '\u{200F}'
            )
        {
            continue;
        }
        cleaned.push(chunk);
        if cleaned.chars().count() >= max_chars {
            break;
        }
    }
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        sanitize_calendar_label("GridMat Updated")
    } else {
        trimmed.to_string()
    }
}

/// Composites a centered frosted glassmorphism live-update HUD with real backdrop blur
/// directly onto an opaque `canvas_rgba` buffer.
pub fn composite_glass_hud_centered(
    canvas_rgba: &mut [u8],
    canvas_w: u32,
    canvas_h: u32,
    info: &GlassHudInfo,
) -> Result<(), RenderError> {
    let w = canvas_w as usize;
    let h = canvas_h as usize;
    let expected = w
        .checked_mul(h)
        .and_then(|p| p.checked_mul(4))
        .ok_or_else(|| RenderError::EncodeFailed("HUD canvas dimension overflow".into()))?;
    if w < 16 || h < 16 || canvas_rgba.len() != expected {
        return Err(RenderError::InvalidDimensions {
            width: canvas_w,
            height: canvas_h,
        });
    }

    let scale = if info.scale_factor.is_finite() {
        info.scale_factor.clamp(1.0, 2.5)
    } else {
        1.0
    };
    let card_w = ((468.0 * scale).round() as usize)
        .min((w.saturating_mul(86) / 100).max(16))
        .max(220.min(w));
    let card_h = ((134.0 * scale).round() as usize)
        .min((h.saturating_mul(40) / 100).max(16))
        .max(84.min(h));
    let radius = (24.0 * scale).min(card_h as f32 * 0.45);
    let border_w = (1.5 * scale).max(1.0);
    let shadow_off_y = 8.0 * scale;
    let shadow_spread = 22.0 * scale;
    let blur_r = ((10.0 * scale).round() as usize).clamp(4, 24);

    let x0 = (w - card_w) / 2;
    let y0 = (h - card_h) / 2;
    let cx = x0 as f32 + card_w as f32 * 0.5;
    let cy = y0 as f32 + card_h as f32 * 0.5;
    let half_w = card_w as f32 * 0.5;
    let half_h = card_h as f32 * 0.5;

    // 1. Extract and 3-pass box-blur the underlying RGB patch inside the card footprint.
    let mut patch_r = vec![0.0f32; card_w * card_h];
    let mut patch_g = vec![0.0f32; card_w * card_h];
    let mut patch_b = vec![0.0f32; card_w * card_h];
    for py in 0..card_h {
        let src_row = (y0 + py) * w * 4;
        let dst_row = py * card_w;
        for px in 0..card_w {
            let off = src_row + (x0 + px) * 4;
            patch_r[dst_row + px] = canvas_rgba[off] as f32;
            patch_g[dst_row + px] = canvas_rgba[off + 1] as f32;
            patch_b[dst_row + px] = canvas_rgba[off + 2] as f32;
        }
    }
    let mut tmp = vec![0.0f32; card_w * card_h];
    for _ in 0..3 {
        box_blur_h(&patch_r, &mut tmp, card_w, card_h, blur_r);
        box_blur_v(&tmp, &mut patch_r, card_w, card_h, blur_r);
        box_blur_h(&patch_g, &mut tmp, card_w, card_h, blur_r);
        box_blur_v(&tmp, &mut patch_g, card_w, card_h, blur_r);
        box_blur_h(&patch_b, &mut tmp, card_w, card_h, blur_r);
        box_blur_v(&tmp, &mut patch_b, card_w, card_h, blur_r);
    }

    // 2. Draw soft outer ambient drop shadow outside the card.
    let pad = (shadow_spread + shadow_off_y).ceil() as usize;
    let sy0 = y0.saturating_sub(pad);
    let sy1 = (y0 + card_h + pad).min(h);
    let sx0 = x0.saturating_sub(pad);
    let sx1 = (x0 + card_w + pad).min(w);
    for y in sy0..sy1 {
        let fy = y as f32 + 0.5;
        let row_off = y * w * 4;
        for x in sx0..sx1 {
            let fx = x as f32 + 0.5;
            let card_d = rounded_rect_sdf(fx - cx, fy - cy, half_w, half_h, radius);
            if card_d < -0.5 {
                continue;
            }
            let sh_d = rounded_rect_sdf(fx - cx, fy - (cy + shadow_off_y), half_w, half_h, radius);
            if sh_d < shadow_spread {
                let t = ((sh_d + 2.0) / (shadow_spread + 2.0)).clamp(0.0, 1.0);
                let falloff = (1.0 - t) * (1.0 - t);
                let a = (falloff * 92.0).round() as u8;
                if a > 0 {
                    let off = row_off + x * 4;
                    let blended = RgbaColor::blend_over_opaque(
                        [
                            canvas_rgba[off],
                            canvas_rgba[off + 1],
                            canvas_rgba[off + 2],
                            255,
                        ],
                        RgbaColor::new(0, 0, 0, a),
                    );
                    canvas_rgba[off..off + 4].copy_from_slice(&blended);
                }
            }
        }
    }

    // 3. Composite frosted glass body + diagonal white sheen + swatch glow + specular rim.
    let sw = info.swatch_surface;
    for py in 0..card_h {
        let fy = (y0 + py) as f32 + 0.5;
        let v_norm = py as f32 / card_h.max(1) as f32;
        let row_off = (y0 + py) * w * 4;
        let patch_row = py * card_w;
        for px in 0..card_w {
            let fx = (x0 + px) as f32 + 0.5;
            let u_norm = px as f32 / card_w.max(1) as f32;
            let d = rounded_rect_sdf(fx - cx, fy - cy, half_w, half_h, radius);
            if d > 1.0 {
                continue;
            }
            let cov = (0.5 - d).clamp(0.0, 1.0);
            let off = row_off + (x0 + px) * 4;

            // Start from blurred backdrop pixel, frosted dark glass tint, sheen, and radial tint.
            let mut r = patch_r[patch_row + px];
            let mut g = patch_g[patch_row + px];
            let mut b = patch_b[patch_row + px];

            // Dark translucent glass core (`rgba(20, 24, 30, 128)` -> ~0.502).
            let glass_a = 128.0 / 255.0;
            r = r * (1.0 - glass_a) + 20.0 * glass_a;
            g = g * (1.0 - glass_a) + 24.0 * glass_a;
            b = b * (1.0 - glass_a) + 30.0 * glass_a;

            // Subtle diagonal top-left white-glass sheen (up to alpha 46).
            let sheen = ((1.0 - (u_norm * 0.55 + v_norm * 0.85)).clamp(0.0, 1.0)).powf(1.6);
            let sheen_a = (sheen * 46.0) / 255.0;
            r = r * (1.0 - sheen_a) + 255.0 * sheen_a;
            g = g * (1.0 - sheen_a) + 255.0 * sheen_a;
            b = b * (1.0 - sheen_a) + 255.0 * sheen_a;

            // Subtle top-left radial glow from active palette surface color.
            let dx = u_norm - 0.14;
            let dy = v_norm - 0.50;
            let glow = (1.0 - (dx * dx + dy * dy).sqrt() / 0.55).clamp(0.0, 1.0);
            let glow_a = glow * glow * 0.20;
            r = r * (1.0 - glow_a) + sw.r as f32 * glow_a;
            g = g * (1.0 - glow_a) + sw.g as f32 * glow_a;
            b = b * (1.0 - glow_a) + sw.b as f32 * glow_a;

            // Blend directional specular border along inner rim (`[-border_w, 0.5]`).
            let border_cov = if d >= -border_w - 0.5 && d <= 0.5 {
                let inner = ((d + border_w + 0.5) / 1.0).clamp(0.0, 1.0);
                let outer = ((0.5 - d) / 1.0).clamp(0.0, 1.0);
                inner.min(outer)
            } else {
                0.0
            };
            if border_cov > 0.0 {
                let rim_grad = (1.0 - (u_norm * 0.5 + v_norm * 0.5)).clamp(0.0, 1.0);
                let rim_a = ((42.0 + rim_grad * 113.0) / 255.0) * border_cov;
                r = r * (1.0 - rim_a) + 255.0 * rim_a;
                g = g * (1.0 - rim_a) + 255.0 * rim_a;
                b = b * (1.0 - rim_a) + 255.0 * rim_a;
            }

            let dst_r = canvas_rgba[off] as f32;
            let dst_g = canvas_rgba[off + 1] as f32;
            let dst_b = canvas_rgba[off + 2] as f32;
            canvas_rgba[off] = (dst_r * (1.0 - cov) + r * cov).round().clamp(0.0, 255.0) as u8;
            canvas_rgba[off + 1] = (dst_g * (1.0 - cov) + g * cov).round().clamp(0.0, 255.0) as u8;
            canvas_rgba[off + 2] = (dst_b * (1.0 - cov) + b * cov).round().clamp(0.0, 255.0) as u8;
            canvas_rgba[off + 3] = 255;
        }
    }

    // 4. Draw left colorway orb + crisp 3-line Swiss typography.
    draw_hud_content_opaque(canvas_rgba, w, h, x0, y0, card_w, card_h, scale, info)?;
    Ok(())
}

/// Renders a standalone transparent RGBA8888 frosted glassmorphism HUD card with drop shadow.
pub fn render_glass_hud_rgba(info: &GlassHudInfo) -> Result<(u32, u32, Vec<u8>), RenderError> {
    let scale = if info.scale_factor.is_finite() {
        info.scale_factor.clamp(1.0, 2.5)
    } else {
        1.0
    };
    let card_w = (468.0 * scale).round() as usize;
    let card_h = (134.0 * scale).round() as usize;
    let pad = (22.0 * scale).round() as usize;
    let w = card_w + pad * 2;
    let h = card_h + pad * 2;
    let radius = (24.0 * scale).min(card_h as f32 * 0.45);
    let border_w = (1.5 * scale).max(1.0);
    let shadow_off_y = 6.0 * scale;
    let shadow_spread = 16.0 * scale;

    let x0 = pad;
    let y0 = pad;
    let cx = w as f32 * 0.5;
    let cy = h as f32 * 0.5;
    let half_w = card_w as f32 * 0.5;
    let half_h = card_h as f32 * 0.5;

    let mut rgba = vec![0u8; w * h * 4];
    let sw = info.swatch_surface;

    for y in 0..h {
        let fy = y as f32 + 0.5;
        let row_off = y * w * 4;
        for x in 0..w {
            let fx = x as f32 + 0.5;
            let d = rounded_rect_sdf(fx - cx, fy - cy, half_w, half_h, radius);
            let off = row_off + x * 4;

            if d > 1.0 {
                // Soft transparent outer drop shadow only.
                let sh_d =
                    rounded_rect_sdf(fx - cx, fy - (cy + shadow_off_y), half_w, half_h, radius);
                if sh_d < shadow_spread {
                    let t = ((sh_d + 2.0) / (shadow_spread + 2.0)).clamp(0.0, 1.0);
                    let falloff = (1.0 - t) * (1.0 - t);
                    let a = (falloff * 96.0).round() as u8;
                    if a > 0 {
                        rgba[off..off + 4].copy_from_slice(&[0, 0, 0, a]);
                    }
                }
                continue;
            }

            let cov = (0.5 - d).clamp(0.0, 1.0);
            let u_norm = (x.saturating_sub(x0) as f32 / card_w.max(1) as f32).clamp(0.0, 1.0);
            let v_norm = (y.saturating_sub(y0) as f32 / card_h.max(1) as f32).clamp(0.0, 1.0);

            // Frosted translucent dark glass body (`~196` alpha).
            let mut r = 22.0f32;
            let mut g = 26.0f32;
            let mut b = 33.0f32;
            let mut a = 196.0f32;

            // Diagonal white-glass sheen.
            let sheen = ((1.0 - (u_norm * 0.55 + v_norm * 0.85)).clamp(0.0, 1.0)).powf(1.5);
            let sheen_a = sheen * 0.20;
            r = r * (1.0 - sheen_a) + 255.0 * sheen_a;
            g = g * (1.0 - sheen_a) + 255.0 * sheen_a;
            b = b * (1.0 - sheen_a) + 255.0 * sheen_a;

            // Subtle top-left radial glow from palette swatch.
            let dx = u_norm - 0.14;
            let dy = v_norm - 0.50;
            let glow = (1.0 - (dx * dx + dy * dy).sqrt() / 0.52).clamp(0.0, 1.0);
            let glow_a = glow * glow * 0.24;
            r = r * (1.0 - glow_a) + sw.r as f32 * glow_a;
            g = g * (1.0 - glow_a) + sw.g as f32 * glow_a;
            b = b * (1.0 - glow_a) + sw.b as f32 * glow_a;

            // Specular border rim (`235..=255` alpha on top-left).
            if d >= -border_w - 0.5 && d <= 0.5 {
                let inner = ((d + border_w + 0.5) / 1.0).clamp(0.0, 1.0);
                let outer = ((0.5 - d) / 1.0).clamp(0.0, 1.0);
                let bc = inner.min(outer);
                let rim_grad = (1.0 - (u_norm * 0.5 + v_norm * 0.5)).clamp(0.0, 1.0);
                let rim_mix = (0.28 + rim_grad * 0.48) * bc;
                r = r * (1.0 - rim_mix) + 255.0 * rim_mix;
                g = g * (1.0 - rim_mix) + 255.0 * rim_mix;
                b = b * (1.0 - rim_mix) + 255.0 * rim_mix;
                a = a.max((212.0 + rim_grad * 43.0) * bc);
            }

            rgba[off] = r.round().clamp(0.0, 255.0) as u8;
            rgba[off + 1] = g.round().clamp(0.0, 255.0) as u8;
            rgba[off + 2] = b.round().clamp(0.0, 255.0) as u8;
            rgba[off + 3] = (a * cov).round().clamp(0.0, 255.0) as u8;
        }
    }

    draw_hud_content_alpha(&mut rgba, w, h, x0, y0, card_w, card_h, scale, info)?;
    Ok((w as u32, h as u32, rgba))
}

/// Renders a standalone premultiplied-BGRA8888 glassmorphism HUD buffer for Win32
/// `UpdateLayeredWindow` (`AC_SRC_ALPHA = 1`, `ULW_ALPHA = 2`).
pub fn render_glass_hud_premul_bgra(
    info: &GlassHudInfo,
) -> Result<(u32, u32, Vec<u8>), RenderError> {
    let (w, h, mut buf) = render_glass_hud_rgba(info)?;
    for px in buf.chunks_exact_mut(4) {
        let a = px[3] as u32;
        let pr = ((px[0] as u32 * a + 127) / 255) as u8;
        let pg = ((px[1] as u32 * a + 127) / 255) as u8;
        let pb = ((px[2] as u32 * a + 127) / 255) as u8;
        px[0] = pb;
        px[1] = pg;
        px[2] = pr;
        px[3] = a as u8;
    }
    Ok((w, h, buf))
}

#[allow(clippy::too_many_arguments)]
fn draw_hud_content_opaque(
    pixels: &mut [u8],
    w: usize,
    h: usize,
    x0: usize,
    y0: usize,
    card_w: usize,
    card_h: usize,
    scale: f32,
    info: &GlassHudInfo,
) -> Result<(), RenderError> {
    draw_orb(pixels, w, h, x0, y0, card_w, card_h, scale, info, false);
    draw_hud_text(pixels, w, h, x0, y0, card_w, card_h, scale, info, false)
}

#[allow(clippy::too_many_arguments)]
fn draw_hud_content_alpha(
    pixels: &mut [u8],
    w: usize,
    h: usize,
    x0: usize,
    y0: usize,
    card_w: usize,
    card_h: usize,
    scale: f32,
    info: &GlassHudInfo,
) -> Result<(), RenderError> {
    draw_orb(pixels, w, h, x0, y0, card_w, card_h, scale, info, true);
    draw_hud_text(pixels, w, h, x0, y0, card_w, card_h, scale, info, true)
}

#[allow(clippy::too_many_arguments)]
fn draw_orb(
    pixels: &mut [u8],
    w: usize,
    h: usize,
    x0: usize,
    y0: usize,
    card_w: usize,
    card_h: usize,
    scale: f32,
    info: &GlassHudInfo,
    preserve_alpha: bool,
) {
    let orb_r = (24.0 * scale)
        .min(card_h as f32 * 0.28)
        .min(card_w as f32 * 0.14);
    let orb_cx = x0 as f32 + (28.0 * scale).min(card_w as f32 * 0.14) + orb_r;
    let orb_cy = y0 as f32 + card_h as f32 * 0.5;
    let bound = (orb_r + 3.0).ceil() as i32;
    let px0 = (orb_cx as i32 - bound).max(0) as usize;
    let px1 = (orb_cx as i32 + bound).min(w as i32 - 1) as usize;
    let py0 = (orb_cy as i32 - bound).max(0) as usize;
    let py1 = (orb_cy as i32 + bound).min(h as i32 - 1) as usize;

    let inner_dot_r = orb_r * 0.36;
    let ring_w = (1.6 * scale).max(1.0);

    for y in py0..=py1 {
        let dy = y as f32 + 0.5 - orb_cy;
        let row_off = y * w * 4;
        for x in px0..=px1 {
            let dx = x as f32 + 0.5 - orb_cx;
            let dist = (dx * dx + dy * dy).sqrt();
            if dist > orb_r + 1.0 {
                continue;
            }
            let off = row_off + x * 4;
            let src = if dist <= inner_dot_r {
                info.swatch_accent
            } else if dist >= orb_r - ring_w {
                RgbaColor::new(255, 255, 255, 235)
            } else {
                info.swatch_surface
            };
            let cov = (orb_r + 0.5 - dist).clamp(0.0, 1.0);
            let a = ((src.a as f32 * cov).round()).clamp(0.0, 255.0) as u8;
            if a == 0 {
                continue;
            }
            let blended = RgbaColor::blend_over_opaque(
                [pixels[off], pixels[off + 1], pixels[off + 2], 255],
                RgbaColor::new(src.r, src.g, src.b, a),
            );
            pixels[off..off + 3].copy_from_slice(&blended[..3]);
            pixels[off + 3] = if preserve_alpha {
                pixels[off + 3].max(a)
            } else {
                255
            };
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_hud_text(
    pixels: &mut [u8],
    w: usize,
    h: usize,
    x0: usize,
    y0: usize,
    card_w: usize,
    card_h: usize,
    scale: f32,
    info: &GlassHudInfo,
    preserve_alpha: bool,
) -> Result<(), RenderError> {
    let mut cache = GlyphCache::new()?;
    let orb_r = (24.0 * scale)
        .min(card_h as f32 * 0.28)
        .min(card_w as f32 * 0.14);
    let text_x = x0 as f32 + (28.0 * scale).min(card_w as f32 * 0.14) + orb_r * 2.0 + 18.0 * scale;
    let right_limit = (x0 + card_w) as f32 - 18.0 * scale;
    let max_text_w = (right_limit - text_x).max(40.0);

    let fit = |cache: &mut GlyphCache, s: &str, desired: f32| -> f32 {
        let sz = desired.clamp(8.0, 72.0);
        let mw = cache.measure_width_display(s, sz);
        if mw > max_text_w && mw > 0.0 {
            (sz * max_text_w / mw).clamp(8.0, 72.0)
        } else {
            sz
        }
    };

    let badge_px = fit(&mut cache, &info.badge, 10.5 * scale);
    let title_px = fit(&mut cache, &info.title, 18.5 * scale);
    let sub_px = fit(&mut cache, &info.subtitle, 11.5 * scale);

    let mid_y = y0 as f32 + card_h as f32 * 0.5;
    let badge_y = mid_y - title_px * 1.15;
    let title_y = mid_y + title_px * 0.26;
    let sub_y = mid_y + title_px * 0.26 + sub_px * 1.85;

    let badge_color = RgbaColor::new(235, 240, 248, 200);
    let title_color = RgbaColor::new(255, 255, 255, 252);
    let sub_color = RgbaColor::new(226, 232, 240, 210);

    let mut scratch_a = if preserve_alpha {
        vec![0u8; w * h * 4]
    } else {
        Vec::new()
    };

    if preserve_alpha {
        // Render text alpha cleanly on top of the translucent card without losing outer alpha.
        let mut copy = pixels.to_vec();
        cache.draw_text_display(
            pixels,
            w,
            h,
            &info.badge,
            text_x,
            badge_y,
            badge_px,
            badge_color,
        );
        cache.draw_text_display(
            pixels,
            w,
            h,
            &info.title,
            text_x,
            title_y,
            title_px,
            title_color,
        );
        cache.draw_text_display(
            pixels,
            w,
            h,
            &info.subtitle,
            text_x,
            sub_y,
            sub_px,
            sub_color,
        );
        scratch_a.copy_from_slice(pixels);
        for i in (0..pixels.len()).step_by(4) {
            if copy[i] != scratch_a[i]
                || copy[i + 1] != scratch_a[i + 1]
                || copy[i + 2] != scratch_a[i + 2]
            {
                copy[i] = scratch_a[i];
                copy[i + 1] = scratch_a[i + 1];
                copy[i + 2] = scratch_a[i + 2];
                copy[i + 3] = copy[i + 3].max(242);
            }
        }
        pixels.copy_from_slice(&copy);
    } else {
        cache.draw_text_display(
            pixels,
            w,
            h,
            &info.badge,
            text_x,
            badge_y,
            badge_px,
            badge_color,
        );
        cache.draw_text_display(
            pixels,
            w,
            h,
            &info.title,
            text_x,
            title_y,
            title_px,
            title_color,
        );
        cache.draw_text_display(
            pixels,
            w,
            h,
            &info.subtitle,
            text_x,
            sub_y,
            sub_px,
            sub_color,
        );
    }

    Ok(())
}

#[inline]
fn rounded_rect_sdf(px: f32, py: f32, half_w: f32, half_h: f32, radius: f32) -> f32 {
    let r = radius.min(half_w).min(half_h).max(0.0);
    let qx = px.abs() - (half_w - r);
    let qy = py.abs() - (half_h - r);
    let ox = qx.max(0.0);
    let oy = qy.max(0.0);
    (ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0) - r
}

fn box_blur_h(src: &[f32], dst: &mut [f32], w: usize, h: usize, r: usize) {
    let win = (r * 2 + 1) as f32;
    for y in 0..h {
        let row = y * w;
        for x in 0..w {
            let start = x.saturating_sub(r);
            let end = (x + r).min(w - 1);
            let mut sum = 0.0f32;
            for i in start..=end {
                sum += src[row + i];
            }
            let missing = (r * 2 + 1) - (end - start + 1);
            sum += src[row + if start == 0 { 0 } else { w - 1 }] * missing as f32;
            dst[row + x] = sum / win;
        }
    }
}

fn box_blur_v(src: &[f32], dst: &mut [f32], w: usize, h: usize, r: usize) {
    let win = (r * 2 + 1) as f32;
    for x in 0..w {
        for y in 0..h {
            let start = y.saturating_sub(r);
            let end = (y + r).min(h - 1);
            let mut sum = 0.0f32;
            for j in start..=end {
                sum += src[j * w + x];
            }
            let missing = (r * 2 + 1) - (end - start + 1);
            sum += src[(if start == 0 { 0 } else { h - 1 }) * w + x] * missing as f32;
            dst[y * w + x] = sum / win;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_info() -> GlassHudInfo {
        GlassHudInfo {
            title: "Swiss Calendar · Swiss Vermilion".to_string(),
            subtitle: "1920x1080 · Style 1 · 12 ms · 0 old versions".to_string(),
            badge: "GRIDMAT · LIVE UPDATE".to_string(),
            swatch_surface: RgbaColor::rgb(0xD9, 0x42, 0x26),
            swatch_accent: RgbaColor::rgb(0xF7, 0xF5, 0xF0),
            scale_factor: 1.0,
        }
    }

    #[test]
    fn standalone_glass_hud_has_transparent_corners_and_premul_invariants() {
        let info = sample_info();
        let (w1, h1, rgba1) = match render_glass_hud_rgba(&info) {
            Ok(v) => v,
            Err(e) => panic!("render_glass_hud_rgba failed: {e}"),
        };
        let (w2, h2, rgba2) = match render_glass_hud_rgba(&info) {
            Ok(v) => v,
            Err(e) => panic!("second render_glass_hud_rgba failed: {e}"),
        };
        assert_eq!((w1, h1), (w2, h2));
        assert_eq!(rgba1, rgba2);
        // Corner pixel must be fully transparent.
        assert_eq!(rgba1[3], 0);
        // Center pixel must be frosted translucent / opaque.
        let center_off = ((h1 as usize / 2) * w1 as usize + (w1 as usize / 2)) * 4;
        assert!(rgba1[center_off + 3] >= 180);

        let (wp, hp, bgra) = match render_glass_hud_premul_bgra(&info) {
            Ok(v) => v,
            Err(e) => panic!("render_glass_hud_premul_bgra failed: {e}"),
        };
        assert_eq!((wp, hp), (w1, h1));
        for px in bgra.chunks_exact(4) {
            let a = px[3];
            assert!(px[0] <= a && px[1] <= a && px[2] <= a);
        }
    }

    #[test]
    fn composite_glass_hud_modifies_center_and_preserves_edges() {
        let w = 640u32;
        let h = 360u32;
        let mut canvas = vec![0x20u8; (w * h * 4) as usize];
        for px in canvas.chunks_exact_mut(4) {
            px[0] = 0xD9;
            px[1] = 0x42;
            px[2] = 0x26;
            px[3] = 0xFF;
        }
        let orig = canvas.clone();
        let res = composite_glass_hud_centered(&mut canvas, w, h, &sample_info());
        assert!(res.is_ok());
        // Top-left corner untouched.
        assert_eq!(&canvas[..4], &orig[..4]);
        // Center pixel modified by glassmorphism card.
        let center_off = ((h as usize / 2) * w as usize + (w as usize / 2)) * 4;
        assert_ne!(
            &canvas[center_off..center_off + 4],
            &orig[center_off..center_off + 4]
        );
    }
}
