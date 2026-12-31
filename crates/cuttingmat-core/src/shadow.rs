use std::sync::{Arc, Mutex, OnceLock};

use rayon::prelude::*;

use crate::config::ShadowProfile;
use crate::palette::{
    linear_q12_to_srgb_q8_table, srgb_to_linear_f32, srgb_to_linear_q12_table, RgbaColor,
};

const LUT_LEN: usize = 1024;
const CANOPY_W: usize = 256;
const CANOPY_H: usize = 144;

/// 8x8 Bayer ordered dithering offsets scaled to Q8 sRGB (`±0.5/255`, i.e., `-126..=+126`).
const BAYER_8X8_Q8: [[i32; 8]; 8] = [
    [-126, 2, -94, 34, -118, 10, -86, 42],
    [66, -62, 98, -30, 74, -54, 106, -22],
    [-78, 50, -110, 18, -70, 58, -102, 26],
    [114, -14, 82, -46, 122, -6, 90, -38],
    [-114, 14, -82, 46, -122, 6, -90, 38],
    [78, -50, 110, -18, 70, -58, 102, -26],
    [-66, 62, -98, 30, -74, 54, -106, 22],
    [126, -2, 94, -34, 118, -10, 86, -42],
];

struct ShadowChannelLuts {
    r: [u16; LUT_LEN],
    g: [u16; LUT_LEN],
    b: [u16; LUT_LEN],
}

/// Applies directional shadow profile, ambient warm/cool tint, and 8x8 Bayer dithering
/// in a single fused parallel row pass using integer LUT arithmetic.
#[allow(clippy::too_many_arguments)]
pub fn apply_shadow_pass(
    pixels: &mut [u8],
    width: usize,
    height: usize,
    profile: ShadowProfile,
    angle_deg: f32,
    softness: f32,
    opacity: f32,
    shadow_tint: RgbaColor,
    solar_warmth: f32,
) {
    let row_bytes = width.saturating_mul(4);
    if width == 0 || height == 0 || pixels.len() < row_bytes.saturating_mul(height) {
        return;
    }
    let op = if opacity.is_finite() {
        opacity.clamp(0.0, 1.0)
    } else {
        0.0
    };
    if op <= 0.0005 {
        return;
    }
    let soft = if softness.is_finite() {
        softness.clamp(0.0, 1.0)
    } else {
        0.55
    };
    let warmth = if solar_warmth.is_finite() {
        solar_warmth.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let ang = if angle_deg.is_finite() {
        angle_deg.to_radians()
    } else {
        32.0f32.to_radians()
    };

    let s2l = srgb_to_linear_q12_table();
    let l2s_q8 = linear_q12_to_srgb_q8_table();
    let channel_luts = build_channel_luts(op, shadow_tint, warmth);

    match profile {
        ShadowProfile::WindowBlinds => {
            apply_window_blinds(pixels, width, height, ang, soft, &channel_luts, s2l, l2s_q8);
        }
        ShadowProfile::BotanicalCanopy => {
            apply_botanical_canopy(pixels, width, height, ang, soft, &channel_luts, s2l, l2s_q8);
        }
        ShadowProfile::StudioVignette => {
            apply_studio_vignette(pixels, width, height, ang, soft, &channel_luts, s2l, l2s_q8);
        }
        ShadowProfile::DiagonalDappled => {
            apply_diagonal_dappled(pixels, width, height, ang, soft, &channel_luts, s2l, l2s_q8);
        }
    }
}

fn build_channel_luts(opacity: f32, shadow_tint: RgbaColor, warmth: f32) -> ShadowChannelLuts {
    let tr = srgb_to_linear_f32(shadow_tint.r);
    let tg = srgb_to_linear_f32(shadow_tint.g);
    let tb = srgb_to_linear_f32(shadow_tint.b);
    let max_t = tr.max(tg).max(tb).max(0.05);
    // Normalize shadow tint as a subtle hue bias in deep shadows.
    let bias_r = 0.65 + 0.35 * (tr / max_t);
    let bias_g = 0.65 + 0.35 * (tg / max_t);
    let bias_b = 0.65 + 0.35 * (tb / max_t);

    // Subtle warm sunlit / cool shadow split driven by offline solar sync warmth.
    let lit_r = 1.0 + 0.045 * warmth;
    let lit_g = 1.0 + 0.010 * warmth;
    let lit_b = 1.0 - 0.045 * warmth;

    let sh_cool_r = 1.0 - 0.04 * (1.0 - warmth * 0.5);
    let sh_cool_g = 1.0;
    let sh_cool_b = 1.0 + 0.05 * (1.0 - warmth * 0.5);

    let mut r = [4096u16; LUT_LEN];
    let mut g = [4096u16; LUT_LEN];
    let mut b = [4096u16; LUT_LEN];

    for i in 0..LUT_LEN {
        let p = i as f32 / (LUT_LEN - 1) as f32;
        let atten = 1.0 - opacity * p;
        let mr = lerp(lit_r, atten * bias_r * sh_cool_r, p);
        let mg = lerp(lit_g, atten * bias_g * sh_cool_g, p);
        let mb = lerp(lit_b, atten * bias_b * sh_cool_b, p);
        let mr = mr.clamp(0.0, 1.25);
        let mg = mg.clamp(0.0, 1.25);
        let mb = mb.clamp(0.0, 1.25);
        r[i] = (mr * 4096.0).round() as u16;
        g[i] = (mg * 4096.0).round() as u16;
        b[i] = (mb * 4096.0).round() as u16;
    }

    ShadowChannelLuts { r, g, b }
}

#[inline]
fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

#[inline]
fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let denom = (edge1 - edge0).max(1e-5);
    let t = ((x - edge0) / denom).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[allow(clippy::too_many_arguments)]
fn apply_window_blinds(
    pixels: &mut [u8],
    width: usize,
    height: usize,
    angle_rad: f32,
    softness: f32,
    luts: &ShadowChannelLuts,
    s2l: &[u16; 256],
    l2s_q8: &[u16; 4097],
) {
    // 1024-entry periodic penumbra LUT scaled to `0..=720` so `slat + x_falloff + y_falloff <= 1023`
    let mut slat_lut = [0u16; LUT_LEN];
    let edge_w = 0.05 + softness * 0.30;
    for (i, slot) in slat_lut.iter_mut().enumerate() {
        let phase = i as f32 / LUT_LEN as f32;
        let dist = (phase - 0.5).abs();
        let occ = 1.0 - smoothstep(0.20 - edge_w * 0.5, 0.20 + edge_w * 0.5, dist);
        *slot = (occ.clamp(0.0, 1.0) * 720.0).round() as u16;
    }

    // Period spans ~6.5 slats across the shortest display dimension.
    let min_dim = width.min(height).max(1) as f32;
    let period_px = (min_dim / 6.5).max(32.0);
    let scale = (LUT_LEN as f32) / period_px;
    let cos_t = angle_rad.cos() * scale;
    let sin_t = angle_rad.sin() * scale;

    // Precompute separable integer projections scaled to Q10.
    let x_proj: Vec<i32> = (0..width)
        .map(|x| (x as f32 * cos_t * 1024.0) as i32)
        .collect();
    let y_proj: Vec<i32> = (0..height)
        .map(|y| (y as f32 * sin_t * 1024.0) as i32)
        .collect();

    // Subtle broad diagonal falloff so opposite corners feel sunlit vs deep interior (max 300).
    let inv_diag = 1.0 / ((width + height).max(1) as f32);
    let x_falloff: Vec<u16> = (0..width)
        .map(|x| ((x as f32 * inv_diag) * 300.0).round() as u16)
        .collect();
    let y_falloff: Vec<u16> = (0..height)
        .map(|y| ((y as f32 * inv_diag) * 300.0).round() as u16)
        .collect();

    let row_bytes = width * 4;
    pixels[..row_bytes * height]
        .par_chunks_exact_mut(row_bytes)
        .enumerate()
        .for_each(|(y, row)| {
            let bayer = &BAYER_8X8_Q8[y & 7];
            let yp = y_proj[y];
            let yf = y_falloff[y];

            let mut x_chunks = x_proj.chunks_exact(8);
            let mut xf_chunks = x_falloff.chunks_exact(8);
            let mut p_chunks = row.chunks_exact_mut(32);

            for ((xp_blk, xf_blk), block) in (&mut x_chunks).zip(&mut xf_chunks).zip(&mut p_chunks)
            {
                for i in 0..8 {
                    let phase = ((xp_blk[i] + yp) >> 10) as usize & (LUT_LEN - 1);
                    let occ = (slat_lut[phase] + xf_blk[i] + yf).min(1023) as usize;
                    shade_pixel(
                        &mut block[i * 4..i * 4 + 3],
                        occ,
                        bayer[i],
                        luts,
                        s2l,
                        l2s_q8,
                    );
                }
            }
            for ((i, (&xp, &xf)), px) in x_chunks
                .remainder()
                .iter()
                .zip(xf_chunks.remainder().iter())
                .enumerate()
                .zip(p_chunks.into_remainder().chunks_exact_mut(4))
            {
                let phase = ((xp + yp) >> 10) as usize & (LUT_LEN - 1);
                let occ = (slat_lut[phase] + xf + yf).min(1023) as usize;
                shade_pixel(&mut px[..3], occ, bayer[i & 7], luts, s2l, l2s_q8);
            }
        });
}

#[allow(clippy::too_many_arguments)]
fn apply_botanical_canopy(
    pixels: &mut [u8],
    width: usize,
    height: usize,
    angle_rad: f32,
    softness: f32,
    luts: &ShadowChannelLuts,
    s2l: &[u16; 256],
    l2s_q8: &[u16; 4097],
) {
    let field = build_canopy_field(angle_rad, softness);
    let row_bytes = width * 4;

    // Precompute horizontal sampling indices & weights once.
    let x_map: Vec<(usize, usize, u32)> = (0..width)
        .map(|x| {
            let u = (x as f32 / width.max(1) as f32) * (CANOPY_W - 1) as f32;
            let x0 = u.floor() as usize;
            let x1 = (x0 + 1).min(CANOPY_W - 1);
            let wx = ((u - x0 as f32) * 256.0).round() as u32;
            (x0, x1, wx)
        })
        .collect();

    pixels[..row_bytes * height]
        .par_chunks_exact_mut(row_bytes)
        .enumerate()
        .for_each(|(y, row)| {
            let bayer = &BAYER_8X8_Q8[y & 7];
            let v = (y as f32 / height.max(1) as f32) * (CANOPY_H - 1) as f32;
            let y0 = v.floor() as usize;
            let y1 = (y0 + 1).min(CANOPY_H - 1);
            let wy = ((v - y0 as f32) * 256.0).round() as u32;
            let inv_wy = 256 - wy;

            let r0 = &field[y0 * CANOPY_W..(y0 + 1) * CANOPY_W];
            let r1 = &field[y1 * CANOPY_W..(y1 + 1) * CANOPY_W];

            // Vertically blend one compact 256-entry row before horizontal upsampling.
            let mut vrow = [0u32; CANOPY_W];
            for i in 0..CANOPY_W {
                vrow[i] = (r0[i] as u32 * inv_wy + r1[i] as u32 * wy) >> 8;
            }

            let mut x = 0usize;
            let mut chunks = row.chunks_exact_mut(32);
            for block in &mut chunks {
                for i in 0..8 {
                    let (x0, x1, wx) = x_map[x + i];
                    let occ = ((vrow[x0] * (256 - wx) + vrow[x1] * wx) >> 8)
                        .min((LUT_LEN - 1) as u32) as usize;
                    shade_pixel(
                        &mut block[i * 4..i * 4 + 3],
                        occ,
                        bayer[i],
                        luts,
                        s2l,
                        l2s_q8,
                    );
                }
                x += 8;
            }
            for (i, px) in chunks.into_remainder().chunks_exact_mut(4).enumerate() {
                let (x0, x1, wx) = x_map[x + i];
                let occ = ((vrow[x0] * (256 - wx) + vrow[x1] * wx) >> 8).min((LUT_LEN - 1) as u32)
                    as usize;
                shade_pixel(&mut px[..3], occ, bayer[(x + i) & 7], luts, s2l, l2s_q8);
            }
        });
}

type CanopyCacheEntry = (u32, u32, Arc<Vec<u16>>);

fn build_canopy_field(angle_rad: f32, softness: f32) -> Arc<Vec<u16>> {
    static CANOPY_CACHE: OnceLock<Mutex<Option<CanopyCacheEntry>>> = OnceLock::new();
    let ang_bits = angle_rad.to_bits();
    let soft_bits = softness.to_bits();
    let cache = CANOPY_CACHE.get_or_init(|| Mutex::new(None));
    if let Ok(guard) = cache.lock() {
        if let Some((a, s, field)) = guard.as_ref() {
            if *a == ang_bits && *s == soft_bits {
                return Arc::clone(field);
            }
        }
    }

    let mut raw = vec![0.0f32; CANOPY_W * CANOPY_H];
    let dir_x = angle_rad.cos();
    let dir_y = angle_rad.sin();

    // Deterministic layered organic frond & leaf clusters drifting diagonally from upper edge.
    let mut state: u64 = 0xB07A_41CA_1EAF_5EED;
    let mut next_f = || -> f32 {
        state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        ((z >> 40) as f32) / ((1u64 << 24) as f32)
    };

    for _ in 0..34 {
        let base_u = next_f();
        let base_v = next_f() * 0.85;
        let cx = (base_u + dir_x * 0.14).clamp(-0.1, 1.1) * CANOPY_W as f32;
        let cy = (base_v + dir_y * 0.14).clamp(-0.1, 1.1) * CANOPY_H as f32;
        let rx = (12.0 + next_f() * 28.0).max(6.0);
        let ry = (5.0 + next_f() * 14.0).max(3.0);
        let theta = angle_rad + (next_f() - 0.5) * 1.4;
        let weight = 0.25 + next_f() * 0.45;
        let ct = theta.cos();
        let st = theta.sin();
        let inv_rx2 = 1.0 / (rx * rx);
        let inv_ry2 = 1.0 / (ry * ry);

        let bound = rx.max(ry) as i32 + 2;
        let min_y = ((cy as i32) - bound).max(0) as usize;
        let max_y = ((cy as i32) + bound).min(CANOPY_H as i32 - 1) as usize;
        let min_x = ((cx as i32) - bound).max(0) as usize;
        let max_x = ((cx as i32) + bound).min(CANOPY_W as i32 - 1) as usize;

        for y in min_y..=max_y {
            let dy = y as f32 - cy;
            let row = y * CANOPY_W;
            for x in min_x..=max_x {
                let dx = x as f32 - cx;
                let lx = dx * ct + dy * st;
                let ly = -dx * st + dy * ct;
                let d2 = lx * lx * inv_rx2 + ly * ly * inv_ry2;
                if d2 < 1.0 {
                    let v = (1.0 - d2) * weight;
                    let slot = &mut raw[row + x];
                    *slot = (*slot + v).min(1.0);
                }
            }
        }
    }

    // 3-pass separable box blur approximating a smooth optical penumbra.
    let radius = (1.0 + softness * 5.0).round() as usize;
    let mut tmp = vec![0.0f32; CANOPY_W * CANOPY_H];
    for _ in 0..3 {
        box_blur_h(&raw, &mut tmp, CANOPY_W, CANOPY_H, radius);
        box_blur_v(&tmp, &mut raw, CANOPY_W, CANOPY_H, radius);
    }

    let built = Arc::new(
        raw.into_iter()
            .map(|v| (v.clamp(0.0, 1.0) * (LUT_LEN - 1) as f32).round() as u16)
            .collect(),
    );
    if let Ok(mut guard) = cache.lock() {
        *guard = Some((ang_bits, soft_bits, Arc::clone(&built)));
    }
    built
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
            // Pad clamped border weight cleanly.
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

#[allow(clippy::too_many_arguments)]
fn apply_studio_vignette(
    pixels: &mut [u8],
    width: usize,
    height: usize,
    angle_rad: f32,
    softness: f32,
    luts: &ShadowChannelLuts,
    s2l: &[u16; 256],
    l2s_q8: &[u16; 4097],
) {
    let mut vig_lut = [0u16; LUT_LEN];
    let inner = 0.12 + (1.0 - softness) * 0.25;
    for (i, slot) in vig_lut.iter_mut().enumerate() {
        let d = (i as f32 / (LUT_LEN - 1) as f32).sqrt();
        let occ = smoothstep(inner, 1.0, d);
        *slot = (occ * (LUT_LEN - 1) as f32).round() as u16;
    }

    // Offset spotlight center slightly opposite the shadow direction.
    let cx = width as f32 * (0.5 - angle_rad.cos() * 0.12);
    let cy = height as f32 * (0.5 - angle_rad.sin() * 0.12);
    let inv_rx = 1.0 / (width.max(1) as f32 * 0.68);
    let inv_ry = 1.0 / (height.max(1) as f32 * 0.68);

    let dx_sq: Vec<usize> = (0..width)
        .map(|x| {
            let d = (x as f32 - cx) * inv_rx;
            ((d * d) * 511.0).round().clamp(0.0, 1023.0) as usize
        })
        .collect();
    let dy_sq: Vec<usize> = (0..height)
        .map(|y| {
            let d = (y as f32 - cy) * inv_ry;
            ((d * d) * 511.0).round().clamp(0.0, 1023.0) as usize
        })
        .collect();

    let row_bytes = width * 4;
    pixels[..row_bytes * height]
        .par_chunks_exact_mut(row_bytes)
        .enumerate()
        .for_each(|(y, row)| {
            let bayer = &BAYER_8X8_Q8[y & 7];
            let ys = dy_sq[y];

            let mut x = 0usize;
            let mut chunks = row.chunks_exact_mut(32);
            for block in &mut chunks {
                for i in 0..8 {
                    let occ = vig_lut[(dx_sq[x + i] + ys).min(LUT_LEN - 1)] as usize;
                    shade_pixel(
                        &mut block[i * 4..i * 4 + 3],
                        occ,
                        bayer[i],
                        luts,
                        s2l,
                        l2s_q8,
                    );
                }
                x += 8;
            }
            for (i, px) in chunks.into_remainder().chunks_exact_mut(4).enumerate() {
                let occ = vig_lut[(dx_sq[x + i] + ys).min(LUT_LEN - 1)] as usize;
                shade_pixel(&mut px[..3], occ, bayer[(x + i) & 7], luts, s2l, l2s_q8);
            }
        });
}

#[allow(clippy::too_many_arguments)]
fn apply_diagonal_dappled(
    pixels: &mut [u8],
    width: usize,
    height: usize,
    angle_rad: f32,
    softness: f32,
    luts: &ShadowChannelLuts,
    s2l: &[u16; 256],
    l2s_q8: &[u16; 4097],
) {
    // Soft diagonal window-mullion bands fused with a low-res organic penumbra field.
    let field = build_canopy_field(angle_rad + 0.22, softness.max(0.45));
    let min_dim = width.min(height).max(1) as f32;
    let period_px = (min_dim / 3.4).max(48.0);
    let scale = (LUT_LEN as f32) / period_px;
    let cos_t = angle_rad.cos() * scale;
    let sin_t = angle_rad.sin() * scale;

    let mut band_lut = [0u16; LUT_LEN];
    let edge_w = 0.14 + softness * 0.28;
    for (i, slot) in band_lut.iter_mut().enumerate() {
        let phase = i as f32 / LUT_LEN as f32;
        let dist = (phase - 0.5).abs();
        let occ = 1.0 - smoothstep(0.24 - edge_w * 0.5, 0.24 + edge_w * 0.5, dist);
        *slot = (occ.clamp(0.0, 1.0) * 580.0).round() as u16;
    }

    let x_proj: Vec<i32> = (0..width)
        .map(|x| (x as f32 * cos_t * 1024.0) as i32)
        .collect();
    let y_proj: Vec<i32> = (0..height)
        .map(|y| (y as f32 * sin_t * 1024.0) as i32)
        .collect();
    let x_map: Vec<(usize, usize, u32)> = (0..width)
        .map(|x| {
            let u = (x as f32 / width.max(1) as f32) * (CANOPY_W - 1) as f32;
            let x0 = u.floor() as usize;
            let x1 = (x0 + 1).min(CANOPY_W - 1);
            let wx = ((u - x0 as f32) * 256.0).round() as u32;
            (x0, x1, wx)
        })
        .collect();

    let row_bytes = width * 4;
    pixels[..row_bytes * height]
        .par_chunks_exact_mut(row_bytes)
        .enumerate()
        .for_each(|(y, row)| {
            let bayer = &BAYER_8X8_Q8[y & 7];
            let yp = y_proj[y];
            let v = (y as f32 / height.max(1) as f32) * (CANOPY_H - 1) as f32;
            let y0 = v.floor() as usize;
            let y1 = (y0 + 1).min(CANOPY_H - 1);
            let wy = ((v - y0 as f32) * 256.0).round() as u32;
            let inv_wy = 256 - wy;

            let r0 = &field[y0 * CANOPY_W..(y0 + 1) * CANOPY_W];
            let r1 = &field[y1 * CANOPY_W..(y1 + 1) * CANOPY_W];
            let mut vrow = [0u32; CANOPY_W];
            for i in 0..CANOPY_W {
                vrow[i] = (r0[i] as u32 * inv_wy + r1[i] as u32 * wy) >> 8;
            }

            let mut x = 0usize;
            let mut chunks = row.chunks_exact_mut(32);
            for block in &mut chunks {
                for i in 0..8 {
                    let phase = ((x_proj[x + i] + yp) >> 10) as usize & (LUT_LEN - 1);
                    let (x0, x1, wx) = x_map[x + i];
                    let canopy_occ = (vrow[x0] * (256 - wx) + vrow[x1] * wx) >> 8;
                    let occ = (band_lut[phase] as u32 + ((canopy_occ * 440) >> 10))
                        .min((LUT_LEN - 1) as u32) as usize;
                    shade_pixel(
                        &mut block[i * 4..i * 4 + 3],
                        occ,
                        bayer[i],
                        luts,
                        s2l,
                        l2s_q8,
                    );
                }
                x += 8;
            }
            for (i, px) in chunks.into_remainder().chunks_exact_mut(4).enumerate() {
                let phase = ((x_proj[x + i] + yp) >> 10) as usize & (LUT_LEN - 1);
                let (x0, x1, wx) = x_map[x + i];
                let canopy_occ = (vrow[x0] * (256 - wx) + vrow[x1] * wx) >> 8;
                let occ = (band_lut[phase] as u32 + ((canopy_occ * 440) >> 10))
                    .min((LUT_LEN - 1) as u32) as usize;
                shade_pixel(&mut px[..3], occ, bayer[(x + i) & 7], luts, s2l, l2s_q8);
            }
        });
}

#[inline(always)]
fn shade_pixel(
    rgb: &mut [u8],
    occ_idx: usize,
    bayer_q8: i32,
    luts: &ShadowChannelLuts,
    s2l: &[u16; 256],
    l2s_q8: &[u16; 4097],
) {
    let lr = ((s2l[rgb[0] as usize] as u32 * luts.r[occ_idx] as u32) >> 12).min(4096) as usize;
    let lg = ((s2l[rgb[1] as usize] as u32 * luts.g[occ_idx] as u32) >> 12).min(4096) as usize;
    let lb = ((s2l[rgb[2] as usize] as u32 * luts.b[occ_idx] as u32) >> 12).min(4096) as usize;

    rgb[0] = ((l2s_q8[lr] as i32 + bayer_q8).clamp(0, 65_280) >> 8) as u8;
    rgb[1] = ((l2s_q8[lg] as i32 + bayer_q8).clamp(0, 65_280) >> 8) as u8;
    rgb[2] = ((l2s_q8[lb] as i32 + bayer_q8).clamp(0, 65_280) >> 8) as u8;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_three_shadow_profiles_modify_pixels_deterministically() {
        let base = vec![128u8; 128 * 96 * 4];
        for profile in [
            ShadowProfile::WindowBlinds,
            ShadowProfile::BotanicalCanopy,
            ShadowProfile::StudioVignette,
            ShadowProfile::DiagonalDappled,
        ] {
            let mut a = base.clone();
            let mut b = base.clone();
            let tint = RgbaColor::rgb(20, 30, 40);
            apply_shadow_pass(&mut a, 128, 96, profile, 32.0, 0.55, 0.35, tint, 0.25);
            apply_shadow_pass(&mut b, 128, 96, profile, 32.0, 0.55, 0.35, tint, 0.25);
            assert_eq!(a, b);
            assert_ne!(a, base, "profile {profile:?} should modulate image");
        }
    }
}
