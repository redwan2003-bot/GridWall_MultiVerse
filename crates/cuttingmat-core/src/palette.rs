use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

use crate::config::RenderError;

/// RGBA pixel color with 8-bit channels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RgbaColor {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl RgbaColor {
    /// Creates an RGBA color.
    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    /// Creates an opaque RGB color (`a = 255`).
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    /// Converts to uppercase `#RRGGBB` hex format.
    pub fn to_rgb_hex(self) -> String {
        format!("#{:02X}{:02X}{:02X}", self.r, self.g, self.b)
    }

    /// Converts to a `tiny_skia::Color`.
    pub fn to_tiny_skia(self) -> tiny_skia::Color {
        tiny_skia::Color::from_rgba8(self.r, self.g, self.b, self.a)
    }

    /// Computes WCAG 2.1 relative luminance in `[0.0, 1.0]`.
    pub fn relative_luminance(self) -> f64 {
        fn channel(c: u8) -> f64 {
            let s = c as f64 / 255.0;
            if s <= 0.04045 {
                s / 12.92
            } else {
                ((s + 0.055) / 1.055).powf(2.4)
            }
        }
        0.2126 * channel(self.r) + 0.7152 * channel(self.g) + 0.0722 * channel(self.b)
    }

    /// Computes WCAG 2.1 contrast ratio between two opaque colors (`>= 1.0`).
    pub fn contrast_ratio(a: Self, b: Self) -> f64 {
        let la = a.relative_luminance();
        let lb = b.relative_luminance();
        let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
        (hi + 0.05) / (lo + 0.05)
    }

    /// Alpha-blends `src` over an opaque `dst` pixel in sRGB space.
    #[inline]
    pub fn blend_over_opaque(dst: [u8; 4], src: Self) -> [u8; 4] {
        let a = src.a as u32;
        if a == 255 {
            return [src.r, src.g, src.b, 255];
        }
        if a == 0 {
            return [dst[0], dst[1], dst[2], 255];
        }
        let inv = 255 - a;
        let r = (src.r as u32 * a + dst[0] as u32 * inv + 127) / 255;
        let g = (src.g as u32 * a + dst[1] as u32 * inv + 127) / 255;
        let b = (src.b as u32 * a + dst[2] as u32 * inv + 127) / 255;
        [r as u8, g as u8, b as u8, 255]
    }
}

/// Resolved concrete RGBA colors used by the renderer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResolvedPalette {
    pub surface: RgbaColor,
    pub minor: RgbaColor,
    pub major: RgbaColor,
    pub border: RgbaColor,
    pub guide: RgbaColor,
    pub text: RgbaColor,
    pub shadow_tint: RgbaColor,
}

/// User-supplied custom palette specified as hex strings (`#RRGGBB` or `#RRGGBBAA`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomPalette {
    pub surface: String,
    pub minor: String,
    pub major: String,
    pub border: String,
    pub guide: String,
    pub text: String,
    #[serde(default)]
    pub shadow_tint: Option<String>,
}

/// Built-in curated palette identifier or custom palette definition.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum PaletteId {
    #[default]
    ClassicCraftGreen,
    MatteCharcoal,
    WarmStudioCream,
    DraftingSlateBlue,
    TerracottaClay,
    SwissVermilion,
    SwissForestGreen,
    SwissObsidianAccent,
    SwissOledBlack,
    Custom(CustomPalette),
}

/// Theme selection mode supporting OS dark/light synchronization.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ThemeMode {
    Light,
    #[default]
    Dark,
    AutoOs,
}

/// Display metadata describing a curated built-in palette.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PaletteMetadata {
    pub id: &'static str,
    pub name: &'static str,
    pub surface_hex: &'static str,
    pub minor_hex: &'static str,
    pub major_hex: &'static str,
    pub is_dark: bool,
    pub wcag_contrast_ratio: f64,
}

/// Parses `#RRGGBB` or `#RRGGBBAA` into an [`RgbaColor`].
pub fn parse_hex_color(hex: &str) -> Result<RgbaColor, RenderError> {
    let raw = hex.as_bytes();
    if raw.first() != Some(&b'#') || (raw.len() != 7 && raw.len() != 9) {
        return Err(RenderError::InvalidHexColor(hex.to_string()));
    }
    if !raw[1..].iter().all(u8::is_ascii_hexdigit) {
        return Err(RenderError::InvalidHexColor(hex.to_string()));
    }

    let parse_byte = |start: usize| -> Result<u8, RenderError> {
        let slice = hex
            .get(start..start + 2)
            .ok_or_else(|| RenderError::InvalidHexColor(hex.to_string()))?;
        u8::from_str_radix(slice, 16).map_err(|_| RenderError::InvalidHexColor(hex.to_string()))
    };

    let r = parse_byte(1)?;
    let g = parse_byte(3)?;
    let b = parse_byte(5)?;
    let a = if raw.len() == 9 { parse_byte(7)? } else { 255 };
    Ok(RgbaColor::new(r, g, b, a))
}

/// Returns metadata for all 5 built-in curated cutting-mat palettes.
pub fn curated_palette_metadata() -> Vec<PaletteMetadata> {
    let entries = [
        (
            "classic_craft_green",
            "Classic Craft Green",
            "#1F4A3C",
            "#4A7063",
            "#E8EFEA",
            true,
        ),
        (
            "matte_charcoal",
            "Matte Charcoal",
            "#181A1C",
            "#3A3F45",
            "#6B737C",
            true,
        ),
        (
            "warm_studio_cream",
            "Warm Studio Cream",
            "#EAE5DC",
            "#C8C0B4",
            "#8F867A",
            false,
        ),
        (
            "drafting_slate_blue",
            "Drafting Slate Blue",
            "#1E2D3B",
            "#465C70",
            "#D5E2EE",
            true,
        ),
        (
            "terracotta_clay",
            "Terracotta Clay",
            "#6E3B30",
            "#946357",
            "#F1DFD6",
            true,
        ),
    ];

    entries
        .into_iter()
        .map(|(id, name, surface_hex, minor_hex, major_hex, is_dark)| {
            let surface = parse_hex_color(surface_hex).unwrap_or(RgbaColor::rgb(0, 0, 0));
            let major = parse_hex_color(major_hex).unwrap_or(RgbaColor::rgb(255, 255, 255));
            PaletteMetadata {
                id,
                name,
                surface_hex,
                minor_hex,
                major_hex,
                is_dark,
                wcag_contrast_ratio: RgbaColor::contrast_ratio(surface, major),
            }
        })
        .collect()
}

/// Returns metadata for the 4 built-in Swiss Typographic Calendar colorways.
pub fn swiss_palette_metadata() -> Vec<PaletteMetadata> {
    let entries = [
        (
            "swiss_vermilion",
            "Swiss Vermilion",
            "#D94226",
            "#E26A54",
            "#F7F5F0",
            true,
        ),
        (
            "swiss_forest_green",
            "Swiss Forest Green",
            "#1F3B2C",
            "#3D5F4C",
            "#F4F5F0",
            true,
        ),
        (
            "swiss_obsidian_accent",
            "Obsidian + Vermilion",
            "#111214",
            "#2A2D33",
            "#D94226",
            true,
        ),
        (
            "swiss_oled_black",
            "Pure OLED Black",
            "#000000",
            "#222222",
            "#EAEAEA",
            true,
        ),
    ];

    entries
        .into_iter()
        .map(|(id, name, surface_hex, minor_hex, major_hex, is_dark)| {
            let surface = parse_hex_color(surface_hex).unwrap_or(RgbaColor::rgb(0, 0, 0));
            let major = parse_hex_color(major_hex).unwrap_or(RgbaColor::rgb(255, 255, 255));
            PaletteMetadata {
                id,
                name,
                surface_hex,
                minor_hex,
                major_hex,
                is_dark,
                wcag_contrast_ratio: RgbaColor::contrast_ratio(surface, major),
            }
        })
        .collect()
}

/// Returns the accent color used for oversized Swiss cropped shapes and Live Today Highlight.
pub fn palette_accent_color(id: &PaletteId, resolved: &ResolvedPalette) -> RgbaColor {
    match id {
        PaletteId::SwissObsidianAccent => RgbaColor::rgb(0xD9, 0x42, 0x26),
        PaletteId::SwissVermilion => RgbaColor::new(0xF7, 0xF5, 0xF0, 0x54),
        PaletteId::SwissForestGreen => RgbaColor::new(0xF4, 0xF5, 0xF0, 0x40),
        PaletteId::SwissOledBlack => RgbaColor::new(0xEA, 0xEA, 0xEA, 0x36),
        _ => RgbaColor::new(resolved.major.r, resolved.major.g, resolved.major.b, 0x44),
    }
}

/// Resolves a [`PaletteId`] into concrete RGBA colors.
pub fn resolve_palette(id: &PaletteId) -> Result<ResolvedPalette, RenderError> {
    let palette = match id {
        PaletteId::ClassicCraftGreen => ResolvedPalette {
            surface: RgbaColor::rgb(0x1F, 0x4A, 0x3C),
            minor: RgbaColor::rgb(0x4A, 0x70, 0x63),
            major: RgbaColor::rgb(0xE8, 0xEF, 0xEA),
            border: RgbaColor::rgb(0xE8, 0xEF, 0xEA),
            guide: RgbaColor::new(0xE8, 0xEF, 0xEA, 0x9E),
            text: RgbaColor::rgb(0xE8, 0xEF, 0xEA),
            shadow_tint: RgbaColor::rgb(0x0B, 0x1E, 0x18),
        },
        PaletteId::MatteCharcoal => ResolvedPalette {
            surface: RgbaColor::rgb(0x18, 0x1A, 0x1C),
            minor: RgbaColor::rgb(0x3A, 0x3F, 0x45),
            major: RgbaColor::rgb(0x6B, 0x73, 0x7C),
            border: RgbaColor::rgb(0x8A, 0x93, 0x9E),
            guide: RgbaColor::new(0x6B, 0x73, 0x7C, 0xB8),
            text: RgbaColor::rgb(0xC0, 0xC8, 0xD0),
            shadow_tint: RgbaColor::rgb(0x08, 0x09, 0x0B),
        },
        PaletteId::WarmStudioCream => ResolvedPalette {
            surface: RgbaColor::rgb(0xEA, 0xE5, 0xDC),
            minor: RgbaColor::rgb(0xC8, 0xC0, 0xB4),
            major: RgbaColor::rgb(0x8F, 0x86, 0x7A),
            border: RgbaColor::rgb(0x6E, 0x66, 0x5B),
            guide: RgbaColor::new(0x8F, 0x86, 0x7A, 0xB8),
            text: RgbaColor::rgb(0x3E, 0x39, 0x32),
            shadow_tint: RgbaColor::rgb(0x46, 0x3E, 0x33),
        },
        PaletteId::DraftingSlateBlue => ResolvedPalette {
            surface: RgbaColor::rgb(0x1E, 0x2D, 0x3B),
            minor: RgbaColor::rgb(0x46, 0x5C, 0x70),
            major: RgbaColor::rgb(0xD5, 0xE2, 0xEE),
            border: RgbaColor::rgb(0xD5, 0xE2, 0xEE),
            guide: RgbaColor::new(0xD5, 0xE2, 0xEE, 0x96),
            text: RgbaColor::rgb(0xD5, 0xE2, 0xEE),
            shadow_tint: RgbaColor::rgb(0x0A, 0x12, 0x1A),
        },
        PaletteId::TerracottaClay => ResolvedPalette {
            surface: RgbaColor::rgb(0x6E, 0x3B, 0x30),
            minor: RgbaColor::rgb(0x94, 0x63, 0x57),
            major: RgbaColor::rgb(0xF1, 0xDF, 0xD6),
            border: RgbaColor::rgb(0xF1, 0xDF, 0xD6),
            guide: RgbaColor::new(0xF1, 0xDF, 0xD6, 0x99),
            text: RgbaColor::rgb(0xF1, 0xDF, 0xD6),
            shadow_tint: RgbaColor::rgb(0x2B, 0x14, 0x10),
        },
        PaletteId::SwissVermilion => ResolvedPalette {
            surface: RgbaColor::rgb(0xD9, 0x42, 0x26),
            minor: RgbaColor::rgb(0xE2, 0x6A, 0x54),
            major: RgbaColor::rgb(0xF7, 0xF5, 0xF0),
            border: RgbaColor::rgb(0xF7, 0xF5, 0xF0),
            guide: RgbaColor::new(0xF7, 0xF5, 0xF0, 0x44),
            text: RgbaColor::rgb(0xF7, 0xF5, 0xF0),
            shadow_tint: RgbaColor::rgb(0x52, 0x14, 0x0A),
        },
        PaletteId::SwissForestGreen => ResolvedPalette {
            surface: RgbaColor::rgb(0x1F, 0x3B, 0x2C),
            minor: RgbaColor::rgb(0x3D, 0x5F, 0x4C),
            major: RgbaColor::rgb(0xF4, 0xF5, 0xF0),
            border: RgbaColor::rgb(0xF4, 0xF5, 0xF0),
            guide: RgbaColor::new(0xF4, 0xF5, 0xF0, 0x38),
            text: RgbaColor::rgb(0xF4, 0xF5, 0xF0),
            shadow_tint: RgbaColor::rgb(0x0A, 0x15, 0x0F),
        },
        PaletteId::SwissObsidianAccent => ResolvedPalette {
            surface: RgbaColor::rgb(0x11, 0x12, 0x14),
            minor: RgbaColor::rgb(0x2A, 0x2D, 0x33),
            major: RgbaColor::rgb(0xD9, 0x42, 0x26),
            border: RgbaColor::rgb(0xF5, 0xF5, 0xF5),
            guide: RgbaColor::new(0xF5, 0xF5, 0xF5, 0x2A),
            text: RgbaColor::rgb(0xF5, 0xF5, 0xF5),
            shadow_tint: RgbaColor::rgb(0x05, 0x05, 0x06),
        },
        PaletteId::SwissOledBlack => ResolvedPalette {
            surface: RgbaColor::rgb(0x00, 0x00, 0x00),
            minor: RgbaColor::rgb(0x22, 0x22, 0x22),
            major: RgbaColor::rgb(0xEA, 0xEA, 0xEA),
            border: RgbaColor::rgb(0xEA, 0xEA, 0xEA),
            guide: RgbaColor::new(0xEA, 0xEA, 0xEA, 0x28),
            text: RgbaColor::rgb(0xEA, 0xEA, 0xEA),
            shadow_tint: RgbaColor::rgb(0x00, 0x00, 0x00),
        },
        PaletteId::Custom(custom) => {
            let surface = parse_hex_color(&custom.surface)?;
            let minor = parse_hex_color(&custom.minor)?;
            let major = parse_hex_color(&custom.major)?;
            let border = parse_hex_color(&custom.border)?;
            let guide = parse_hex_color(&custom.guide)?;
            let text = parse_hex_color(&custom.text)?;
            let shadow_tint = match &custom.shadow_tint {
                Some(hex) => parse_hex_color(hex)?,
                None => RgbaColor::rgb(
                    ((surface.r as f32) * 0.35).round() as u8,
                    ((surface.g as f32) * 0.35).round() as u8,
                    ((surface.b as f32) * 0.35).round() as u8,
                ),
            };
            ResolvedPalette {
                surface,
                minor,
                major,
                border,
                guide,
                text,
                shadow_tint,
            }
        }
    };
    Ok(palette)
}

/// Converts a single sRGB channel `[0, 255]` into linear `[0.0, 1.0]` using a cached LUT.
#[inline]
pub fn srgb_to_linear_f32(c: u8) -> f32 {
    static LUT: OnceLock<[f32; 256]> = OnceLock::new();
    let table = LUT.get_or_init(|| {
        let mut arr = [0.0f32; 256];
        for (i, slot) in arr.iter_mut().enumerate() {
            let s = i as f32 / 255.0;
            *slot = if s <= 0.04045 {
                s / 12.92
            } else {
                ((s + 0.055) / 1.055).powf(2.4)
            };
        }
        arr
    });
    table[c as usize]
}

/// Converts a linear light value `[0.0, 1.0]` to sRGB `[0, 255]`.
#[inline]
pub fn linear_to_srgb_u8(lin: f32) -> u8 {
    let clamped = lin.clamp(0.0, 1.0);
    let s = if clamped <= 0.003_130_8 {
        clamped * 12.92
    } else {
        1.055 * clamped.powf(1.0 / 2.4) - 0.055
    };
    (s * 255.0 + 0.5).clamp(0.0, 255.0) as u8
}

/// Cached sRGB -> linear Q12 table (`0..=4096`).
pub fn srgb_to_linear_q12_table() -> &'static [u16; 256] {
    static LUT: OnceLock<[u16; 256]> = OnceLock::new();
    LUT.get_or_init(|| {
        let mut arr = [0u16; 256];
        for (i, slot) in arr.iter_mut().enumerate() {
            *slot = (srgb_to_linear_f32(i as u8) * 4096.0).round() as u16;
        }
        arr
    })
}

/// Cached linear Q12 (`0..=4096`) -> sRGB Q8 (`0..=65280`, i.e., `255 * 256`) table for Bayer dithering.
pub fn linear_q12_to_srgb_q8_table() -> &'static [u16; 4097] {
    static LUT: OnceLock<[u16; 4097]> = OnceLock::new();
    LUT.get_or_init(|| {
        let mut arr = [0u16; 4097];
        for (i, slot) in arr.iter_mut().enumerate() {
            let lin = (i as f32) / 4096.0;
            let s = if lin <= 0.003_130_8 {
                lin * 12.92
            } else {
                1.055 * lin.powf(1.0 / 2.4) - 0.055
            };
            *slot = (s.clamp(0.0, 1.0) * 65_280.0).round() as u16;
        }
        arr
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_valid_and_rejects_invalid_hex() {
        assert_eq!(
            parse_hex_color("#1F4A3C").ok(),
            Some(RgbaColor::rgb(0x1F, 0x4A, 0x3C))
        );
        assert_eq!(
            parse_hex_color("#e8efea80").ok(),
            Some(RgbaColor::new(0xE8, 0xEF, 0xEA, 0x80))
        );
        assert!(parse_hex_color("1F4A3C").is_err());
        assert!(parse_hex_color("#1F4A").is_err());
        assert!(parse_hex_color("#+14A3C").is_err());
        assert!(parse_hex_color("#GGGGGG").is_err());
        assert!(parse_hex_color("#1F4A3CFF0").is_err());
    }

    #[test]
    fn curated_palettes_match_spec_hex_and_contrast() {
        let meta = curated_palette_metadata();
        assert_eq!(meta.len(), 5);
        assert_eq!(meta[0].surface_hex, "#1F4A3C");
        assert_eq!(meta[0].major_hex, "#E8EFEA");
        assert_eq!(meta[1].surface_hex, "#181A1C");
        assert_eq!(meta[1].minor_hex, "#3A3F45");
        assert_eq!(meta[1].major_hex, "#6B737C");
        assert_eq!(meta[2].surface_hex, "#EAE5DC");
        assert_eq!(meta[2].minor_hex, "#C8C0B4");
        assert_eq!(meta[2].major_hex, "#8F867A");
        assert_eq!(meta[3].surface_hex, "#1E2D3B");
        assert_eq!(meta[3].major_hex, "#D5E2EE");
        assert_eq!(meta[4].surface_hex, "#6E3B30");
        assert_eq!(meta[4].major_hex, "#F1DFD6");

        for entry in meta {
            assert!(entry.wcag_contrast_ratio > 2.5, "palette {}", entry.id);
        }

        let all_ids = [
            PaletteId::ClassicCraftGreen,
            PaletteId::MatteCharcoal,
            PaletteId::WarmStudioCream,
            PaletteId::DraftingSlateBlue,
            PaletteId::TerracottaClay,
        ];
        for id in all_ids {
            let p = resolve_palette(&id);
            assert!(p.is_ok());
        }
    }

    #[test]
    fn custom_palette_uses_default_shadow_tint_when_omitted() {
        let custom = CustomPalette {
            surface: "#203040".into(),
            minor: "#405060".into(),
            major: "#E0E8F0".into(),
            border: "#F0F4F8".into(),
            guide: "#A0B0C080".into(),
            text: "#FFFFFF".into(),
            shadow_tint: None,
        };
        let resolved = resolve_palette(&PaletteId::Custom(custom));
        assert!(resolved.is_ok());
        if let Ok(p) = resolved {
            assert!(p.shadow_tint.r < p.surface.r);
            assert!(p.shadow_tint.g < p.surface.g);
            assert!(p.shadow_tint.b < p.surface.b);
        }
    }
}
