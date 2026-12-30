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

    let mut out = Vec::with_capacity(total_size);
    // BITMAPFILEHEADER (14 bytes)
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&(total_size as u32).to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes()); // reserved1
    out.extend_from_slice(&0u16.to_le_bytes()); // reserved2
    out.extend_from_slice(&(BMP_PIXEL_OFFSET as u32).to_le_bytes());

    // BITMAPINFOHEADER (40 bytes)
    out.extend_from_slice(&(BMP_INFO_HEADER_LEN as u32).to_le_bytes());
    out.extend_from_slice(&(output.width_px as i32).to_le_bytes());
    out.extend_from_slice(&(output.height_px as i32).to_le_bytes()); // bottom-up
    out.extend_from_slice(&1u16.to_le_bytes()); // planes
    out.extend_from_slice(&32u16.to_le_bytes()); // bit count
    out.extend_from_slice(&0u32.to_le_bytes()); // BI_RGB uncompressed
    out.extend_from_slice(&(pixel_bytes as u32).to_le_bytes());
    out.extend_from_slice(&2835i32.to_le_bytes()); // ~72 DPI X
    out.extend_from_slice(&2835i32.to_le_bytes()); // ~72 DPI Y
    out.extend_from_slice(&0u32.to_le_bytes()); // colors used
    out.extend_from_slice(&0u32.to_le_bytes()); // important colors

    let row_bytes = w * 4;
    for y in (0..h).rev() {
        let src_row = &output.rgba_pixels[y * row_bytes..(y + 1) * row_bytes];
        for px in src_row.chunks_exact(4) {
            out.push(px[2]); // B
            out.push(px[1]); // G
            out.push(px[0]); // R
            out.push(px[3]); // A
        }
    }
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
}
