---
trigger: model_decision
description: Apply when editing crates/cuttingmat-core rendering, geometry, EDID, palette, grain, shadow, typography, or hashing code.
---

# Rust Core Engine Rules (`cuttingmat-core`)

1. **Zero Unsafe Code:** Maintain `#![forbid(unsafe_code)]` at the crate root.
2. **No Panics in Library Code:** Maintain `#![deny(clippy::unwrap_used, clippy::expect_used)]` across library modules. Return typed `RenderError` variants on invalid inputs.
3. **Deterministic Pixel-Perfect Math:**
   - Odd-pixel stroke lines (1px hairlines) snap strictly to `floor(coord) + 0.5` (pixel center) with exact integer span rasterization for axis-aligned lines to prevent fractional-DPI anti-aliasing blur.
   - Even-pixel strokes (2px borders/major lines) snap strictly to integer boundaries.
   - In Symmetric Mode, solve `cols = floor(usable_w / cell_px)` and `rows = floor(usable_h / cell_px)` and center the grid so left/right and top/bottom outer margins match within `<= 1 px`.
4. **Canvas & Memory Bounds:** Reject `width_px == 0`, `height_px == 0`, dimensions `> 16384`, or RGBA allocation `> 512 MiB` before allocating.
5. **EDID Sanity Guard:** Reject EDID dimensions that are non-finite, `<= 0`, diverge `> 25%` from pixel aspect ratio, or yield `< 40 PPI` or `> 600 PPI`. Fall back cleanly to Credit-Card Calibration (`85.60 × 53.98 mm`) or logical DPI.
6. **Zero External Font Paths:** Embed SIL OFL 1.1 typography (`JetBrainsMono-Regular.ttf`) via `include_bytes!`.
7. **State Short-Circuiting:** Hash canonical effective display/config/runtime inputs via `blake3` and return `Unchanged` with zero raster work on hash match.
8. **Performance Budgets:** Keep 4K (`3840×2160`) Flat `< 25 ms`, 4K Full-Shadow `< 60 ms`, and stripped static library `< 5 MB`.
