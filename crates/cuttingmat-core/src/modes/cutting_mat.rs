//! Cutting Mat rendering mode helper module.
//!
//! Preserves the existing procedural cutting-mat pipeline byte-for-byte.

use crate::config::{MatConfig, RenderError, RuntimeState};
use crate::geometry::{DisplayGeometry, GridLayout};

/// Entry wrapper delegating to the canonical cutting-mat renderer.
pub fn render_cutting_mat(
    display: &DisplayGeometry,
    config: &MatConfig,
    runtime: &RuntimeState,
    layout: GridLayout,
    state_hash: [u8; 32],
    byte_len: usize,
) -> Result<crate::renderer::RenderOutput, RenderError> {
    crate::renderer::render_cutting_mat_internal(
        display, config, runtime, layout, state_hash, byte_len,
    )
}
