use std::sync::{Arc, Mutex, OnceLock};

use rayon::prelude::*;

use crate::palette::{linear_q12_to_srgb_q8_table, srgb_to_linear_f32, RgbaColor};

/// Edge size in pixels of the seamless toroidal blue-noise grain tile.
pub const GRAIN_TILE_SIZE: usize = 256;
const TILE_LEN: usize = GRAIN_TILE_SIZE * GRAIN_TILE_SIZE;

/// Returns the cached deterministic toroidal high-pass blue-noise grain tile (`-127..=127`).
pub fn grain_tile() -> &'static [i8; TILE_LEN] {
    static TILE: OnceLock<Box<[i8; TILE_LEN]>> = OnceLock::new();
    TILE.get_or_init(generate_blue_noise_tile).as_ref()
}

/// Generates a zero-mean toroidal high-pass (blue-noise-like) micro-grain tile.
fn generate_blue_noise_tile() -> Box<[i8; TILE_LEN]> {
    let mut state: u64 = 0x4752_4944_4D41_5431; // "GRIDMAT1"
    let mut next_f32 = || -> f32 {
        // SplitMix64 deterministic PRNG
        state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        ((z >> 40) as f32) * (2.0 / ((1u64 << 24) as f32)) - 1.0
    };

    let mut raw = vec![0.0f32; TILE_LEN];
    for slot in &mut raw {
        *slot = next_f32();
    }

    // Subtract 3-pass toroidal separable 3-tap box blur to push energy into high frequencies.
    let mut blur_a = raw.clone();
    let mut blur_b = vec![0.0f32; TILE_LEN];
    for _ in 0..3 {
        // Horizontal pass (toroidal wrap)
        for y in 0..GRAIN_TILE_SIZE {
            let row = y * GRAIN_TILE_SIZE;
            for x in 0..GRAIN_TILE_SIZE {
                let xl = (x + GRAIN_TILE_SIZE - 1) & (GRAIN_TILE_SIZE - 1);
                let xr = (x + 1) & (GRAIN_TILE_SIZE - 1);
                blur_b[row + x] =
                    (blur_a[row + xl] + blur_a[row + x] * 2.0 + blur_a[row + xr]) * 0.25;
            }
        }
        // Vertical pass (toroidal wrap)
        for y in 0..GRAIN_TILE_SIZE {
            let yu = ((y + GRAIN_TILE_SIZE - 1) & (GRAIN_TILE_SIZE - 1)) * GRAIN_TILE_SIZE;
            let yc = y * GRAIN_TILE_SIZE;
            let yd = ((y + 1) & (GRAIN_TILE_SIZE - 1)) * GRAIN_TILE_SIZE;
            for x in 0..GRAIN_TILE_SIZE {
                blur_a[yc + x] = (blur_b[yu + x] + blur_b[yc + x] * 2.0 + blur_b[yd + x]) * 0.25;
            }
        }
    }

    let mut hp = vec![0.0f32; TILE_LEN];
    let mut sum = 0.0f64;
    let mut max_abs = 1e-6f32;
    for i in 0..TILE_LEN {
        let v = raw[i] - blur_a[i];
        hp[i] = v;
        sum += v as f64;
    }
    let mean = (sum / TILE_LEN as f64) as f32;
    for v in &mut hp {
        *v -= mean;
        let a = v.abs();
        if a > max_abs {
            max_abs = a;
        }
    }

    let inv = 127.0 / max_abs;
    let mut out = vec![0i8; TILE_LEN];
    for (dst, &src) in out.iter_mut().zip(hp.iter()) {
        *dst = (src * inv).round().clamp(-127.0, 127.0) as i8;
    }

    // Exact fixed-size conversion without panic.
    let mut boxed = Box::new([0i8; TILE_LEN]);
    boxed.copy_from_slice(&out);
    boxed
}

/// Builds a pre-blended `256x256` RGBA surface tile with blue-noise micro-grain in linear sRGB.
pub fn build_surface_tile(surface: RgbaColor, grain_opacity: f32) -> Box<[u8; TILE_LEN * 4]> {
    let mut tile = Box::new([0u8; TILE_LEN * 4]);
    let opacity = if grain_opacity.is_finite() {
        grain_opacity.clamp(0.0, 0.04)
    } else {
        0.0
    };

    if opacity <= 0.0 {
        let px = [surface.r, surface.g, surface.b, 255];
        for chunk in tile.chunks_exact_mut(4) {
            chunk.copy_from_slice(&px);
        }
        return tile;
    }

    let base_r = srgb_to_linear_f32(surface.r) * 4096.0;
    let base_g = srgb_to_linear_f32(surface.g) * 4096.0;
    let base_b = srgb_to_linear_f32(surface.b) * 4096.0;
    let l2s_q8 = linear_q12_to_srgb_q8_table();
    let noise = grain_tile();
    let scale = (opacity / 127.0) * 4096.0;

    for (i, chunk) in tile.chunks_exact_mut(4).enumerate() {
        let delta = noise[i] as f32 * scale;
        let ri = (base_r + delta).round().clamp(0.0, 4096.0) as usize;
        let gi = (base_g + delta).round().clamp(0.0, 4096.0) as usize;
        let bi = (base_b + delta).round().clamp(0.0, 4096.0) as usize;
        chunk[0] = ((l2s_q8[ri] as u32 + 128) >> 8).min(255) as u8;
        chunk[1] = ((l2s_q8[gi] as u32 + 128) >> 8).min(255) as u8;
        chunk[2] = ((l2s_q8[bi] as u32 + 128) >> 8).min(255) as u8;
        chunk[3] = 255;
    }
    tile
}

type SurfaceTileEntry = (RgbaColor, u32, Arc<[u8; TILE_LEN * 4]>);

fn cached_surface_tile(surface: RgbaColor, grain_opacity: f32) -> Arc<[u8; TILE_LEN * 4]> {
    static SURFACE_CACHE: OnceLock<Mutex<Option<SurfaceTileEntry>>> = OnceLock::new();
    let clamped_op = if grain_opacity.is_finite() {
        grain_opacity.clamp(0.0, 0.04)
    } else {
        0.0
    };
    let op_bits = clamped_op.to_bits();
    let cache = SURFACE_CACHE.get_or_init(|| Mutex::new(None));
    if let Ok(guard) = cache.lock() {
        if let Some((c, bits, tile)) = guard.as_ref() {
            if *c == surface && *bits == op_bits {
                return Arc::clone(tile);
            }
        }
    }
    let built: Arc<[u8; TILE_LEN * 4]> = Arc::from(build_surface_tile(surface, clamped_op));
    if let Ok(mut guard) = cache.lock() {
        *guard = Some((surface, op_bits, Arc::clone(&built)));
    }
    built
}

/// Fills an RGBA canvas in parallel by tiling the pre-blended surface tile row-by-row.
pub fn fill_surface_background(
    pixels: &mut [u8],
    width: usize,
    height: usize,
    surface: RgbaColor,
    grain_opacity: f32,
) {
    let row_bytes = width.saturating_mul(4);
    if row_bytes == 0 || height == 0 || pixels.len() < row_bytes.saturating_mul(height) {
        return;
    }

    if !grain_opacity.is_finite() || grain_opacity <= 0.0 {
        // Fill one base row then replicate in parallel using fast slice copies.
        let mut base_row = vec![0u8; row_bytes];
        let px = [surface.r, surface.g, surface.b, 255];
        for chunk in base_row.chunks_exact_mut(4) {
            chunk.copy_from_slice(&px);
        }
        pixels[..row_bytes * height]
            .par_chunks_exact_mut(row_bytes)
            .for_each(|row| {
                row.copy_from_slice(&base_row);
            });
        return;
    }

    let tile = cached_surface_tile(surface, grain_opacity);
    let tile_row_bytes = GRAIN_TILE_SIZE * 4;

    pixels[..row_bytes * height]
        .par_chunks_exact_mut(row_bytes)
        .enumerate()
        .for_each(|(y, row)| {
            let ty = y & (GRAIN_TILE_SIZE - 1);
            let src_row = &tile[ty * tile_row_bytes..(ty + 1) * tile_row_bytes];
            let mut offset = 0usize;
            while offset < row_bytes {
                let take = (row_bytes - offset).min(tile_row_bytes);
                row[offset..offset + take].copy_from_slice(&src_row[..take]);
                offset += take;
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grain_tile_is_deterministic_and_zero_mean() {
        let t1 = grain_tile();
        let t2 = grain_tile();
        assert_eq!(t1, t2);
        let mean = t1.iter().map(|&v| v as f64).sum::<f64>() / TILE_LEN as f64;
        assert!(mean.abs() < 1.0, "expected near-zero mean, got {mean}");
    }

    #[test]
    fn zero_grain_fills_exact_solid_surface() {
        let mut buf = vec![0u8; 32 * 32 * 4];
        let c = RgbaColor::rgb(0x1F, 0x4A, 0x3C);
        fill_surface_background(&mut buf, 32, 32, c, 0.0);
        for px in buf.chunks_exact(4) {
            assert_eq!(px, [0x1F, 0x4A, 0x3C, 255]);
        }
    }
}
