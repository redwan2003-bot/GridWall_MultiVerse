use rayon::prelude::*;

use crate::config::RenderError;
use crate::renderer::RenderOutput;

const BMP_FILE_HEADER_LEN: usize = 14;
const BMP_INFO_HEADER_LEN: usize = 40;
const BMP_PIXEL_OFFSET: usize = BMP_FILE_HEADER_LEN + BMP_INFO_HEADER_LEN;

fn validate_output_buffer(output: &RenderOutput) -> Result<(usize, usize), RenderError> {
    let w = output.width_px as usize;
    let h = output.height_px as usize;
    let expected = w
        .checked_mul(h)
        .and_then(|p| p.checked_mul(4))
        .ok_or_else(|| RenderError::EncodeFailed("buffer dimension overflow".into()))?;
    if output.rgba_pixels.len() != expected {
        return Err(RenderError::EncodeFailed(format!(
            "RGBA length mismatch: got {}, expected {expected}",
            output.rgba_pixels.len()
        )));
    }
    Ok((w, h))
}

/// Encodes a [`RenderOutput`] as an RGBA8 PNG using fast compression.
pub fn encode_png(output: &RenderOutput) -> Result<Vec<u8>, RenderError> {
    let (w, h) = validate_output_buffer(output)?;
    let mut encoded = Vec::with_capacity((w * h / 2).max(1024));
    {
        let mut encoder = png::Encoder::new(&mut encoded, output.width_px, output.height_px);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(png::Compression::Fast);
        let mut writer = encoder
            .write_header()
            .map_err(|e| RenderError::EncodeFailed(format!("PNG header error: {e}")))?;
        writer
            .write_image_data(&output.rgba_pixels)
            .map_err(|e| RenderError::EncodeFailed(format!("PNG write error: {e}")))?;
    }
    Ok(encoded)
}

/// Encodes a [`RenderOutput`] as a 32-bit uncompressed BGRA bottom-up Windows BMP.
pub fn encode_bmp(output: &RenderOutput) -> Result<Vec<u8>, RenderError> {
    let (w, h) = validate_output_buffer(output)?;
    let pixel_bytes = w
        .checked_mul(h)
        .and_then(|p| p.checked_mul(4))
        .ok_or_else(|| RenderError::EncodeFailed("BMP pixel size overflow".into()))?;
    let total_size = BMP_PIXEL_OFFSET
        .checked_add(pixel_bytes)
        .ok_or_else(|| RenderError::EncodeFailed("BMP total size overflow".into()))?;
    if total_size > u32::MAX as usize {
        return Err(RenderError::EncodeFailed(
            "BMP output exceeds 32-bit file size header limit".into(),
        ));
    }

    let mut out = vec![0u8; total_size];
    // BITMAPFILEHEADER (14 bytes)
    out[0..2].copy_from_slice(b"BM");
    out[2..6].copy_from_slice(&(total_size as u32).to_le_bytes());
    out[6..8].copy_from_slice(&0u16.to_le_bytes()); // reserved1
    out[8..10].copy_from_slice(&0u16.to_le_bytes()); // reserved2
    out[10..14].copy_from_slice(&(BMP_PIXEL_OFFSET as u32).to_le_bytes());

    // BITMAPINFOHEADER (40 bytes)
    out[14..18].copy_from_slice(&(BMP_INFO_HEADER_LEN as u32).to_le_bytes());
    out[18..22].copy_from_slice(&(output.width_px as i32).to_le_bytes());
    out[22..26].copy_from_slice(&(output.height_px as i32).to_le_bytes()); // bottom-up
    out[26..28].copy_from_slice(&1u16.to_le_bytes()); // planes
    out[28..30].copy_from_slice(&32u16.to_le_bytes()); // bit count
    out[30..34].copy_from_slice(&0u32.to_le_bytes()); // BI_RGB uncompressed
    out[34..38].copy_from_slice(&(pixel_bytes as u32).to_le_bytes());
    out[38..42].copy_from_slice(&2835i32.to_le_bytes()); // ~72 DPI X
    out[42..46].copy_from_slice(&2835i32.to_le_bytes()); // ~72 DPI Y
    out[46..50].copy_from_slice(&0u32.to_le_bytes()); // colors used
    out[50..54].copy_from_slice(&0u32.to_le_bytes()); // important colors

    let row_bytes = w * 4;
    let src = &output.rgba_pixels;
    out[BMP_PIXEL_OFFSET..]
        .par_chunks_exact_mut(row_bytes)
        .enumerate()
        .for_each(|(dst_idx, dst_row)| {
            let src_y = h - 1 - dst_idx;
            let src_row = &src[src_y * row_bytes..(src_y + 1) * row_bytes];
            for (d, s) in dst_row.chunks_exact_mut(4).zip(src_row.chunks_exact(4)) {
                d[0] = s[2]; // B
                d[1] = s[1]; // G
                d[2] = s[0]; // R
                d[3] = s[3]; // A
            }
        });
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{MatConfig, RuntimeState};
    use crate::geometry::DisplayGeometry;
    use crate::renderer::render;

    #[test]
    fn encodes_valid_png_and_bmp_headers() -> Result<(), RenderError> {
        let out = render(
            &DisplayGeometry::new("DP-1", 64, 48),
            &MatConfig::default(),
            &RuntimeState::default(),
        )?;

        let png_bytes = encode_png(&out)?;
        assert!(png_bytes.starts_with(b"\x89PNG\r\n\x1a\n"));

        let bmp_bytes = encode_bmp(&out)?;
        assert!(bmp_bytes.starts_with(b"BM"));
        assert_eq!(bmp_bytes.len(), 54 + 64 * 48 * 4);
        assert_eq!(
            u32::from_le_bytes([bmp_bytes[2], bmp_bytes[3], bmp_bytes[4], bmp_bytes[5]]) as usize,
            bmp_bytes.len()
        );
        Ok(())
    }

    #[test]
    fn parallel_encode_bmp_writes_exact_bottom_up_bgra_pixels() -> Result<(), RenderError> {
        let mut out = render(
            &DisplayGeometry::new("DP-BMP", 2, 2),
            &MatConfig::default(),
            &RuntimeState::default(),
        )?;
        // Row 0 (top): Red, Green. Row 1 (bottom): Blue, White.
        out.rgba_pixels = vec![
            255, 0, 0, 255, 0, 255, 0, 255, // top row
            0, 0, 255, 255, 255, 255, 255, 255, // bottom row
        ];
        let bmp = encode_bmp(&out)?;
        // Bottom-up BGRA: bottom row first (Blue, White), then top row (Red, Green).
        assert_eq!(
            &bmp[BMP_PIXEL_OFFSET..],
            &[
                255, 0, 0, 255, 255, 255, 255, 255, // bottom row in BGRA
                0, 0, 255, 255, 0, 255, 0, 255, // top row in BGRA
            ]
        );
        Ok(())
    }
}
