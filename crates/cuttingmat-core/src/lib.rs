#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]

//! Pure Rust, offline-first procedural cutting-mat wallpaper rendering engine.

pub mod config;
pub mod edid;
pub mod encode;
pub mod geometry;
pub mod grain;
pub mod hash;
pub mod palette;
pub mod renderer;
pub mod shadow;
pub mod typography;

pub use config::{
    AlignmentMode, GridVariant, MatConfig, MeasurementSystem, OledShiftConfig, PaperGuide,
    RenderError, RulerPlacement, RuntimeState, ShadowProfile, SolarSyncConfig, VisualMode,
    ISO_ID1_CARD_HEIGHT_MM, ISO_ID1_CARD_WIDTH_MM, MAX_CANVAS_DIM, MAX_CONFIG_BYTES,
    MAX_CONFIG_DEPTH, MAX_RGBA_BYTES,
};
pub use edid::{
    compute_credit_card_ppi, evaluate_edid, CalibrationProfile, EdidStatus, ResolvedScale,
};
pub use encode::{encode_bmp, encode_png};
pub use geometry::{
    compute_layout, compute_oled_shift, snap_hairline, DisplayGeometry, GridLayout, RectPx,
    SafeInsets,
};
pub use grain::{build_surface_tile, fill_surface_background, grain_tile, GRAIN_TILE_SIZE};
pub use hash::{compute_solar_state, compute_state_hash, state_hash_hex, SolarState};
pub use palette::{
    curated_palette_metadata, parse_hex_color, resolve_palette, CustomPalette, PaletteId,
    PaletteMetadata, ResolvedPalette, RgbaColor, ThemeMode,
};
pub use renderer::{render, render_if_changed, RenderDecision, RenderOutput};
pub use shadow::apply_shadow_pass;
pub use typography::{embedded_font, pick_ruler_step, render_labels_and_stamp, GlyphCache};

/// Crate version string.
pub fn core_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

#[cfg(test)]
mod tests {
    use super::core_version;

    #[test]
    fn exposes_version() {
        assert!(!core_version().is_empty());
    }
}
