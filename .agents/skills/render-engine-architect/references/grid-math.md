# GridMat Mathematical & Rendering Reference

## 1. Canvas Bounds & Memory Ceiling
- Valid pixel dimensions: `1 <= width_px <= 16384`, `1 <= height_px <= 16384`.
- Checked byte size: `width_px.checked_mul(height_px)?.checked_mul(4)? <= 536_870_912` (`512 MiB`).
- Scale factor: finite and within `0.25..=8.0`.

## 2. Safe-Area Frame
```text
usable_left   = safe_insets.left + user_padding_px
usable_top    = safe_insets.top + user_padding_px
usable_right  = width_px - (safe_insets.right + user_padding_px)
usable_bottom = height_px - (safe_insets.bottom + user_padding_px)
usable_w      = usable_right - usable_left
usable_h      = usable_bottom - usable_top
```
Reserve gutter space inside the frame when edge rulers are enabled so ruler ticks and labels never clip into OS chrome or notches.

## 3. Symmetric Pixel-Perfect Alignment (Default)
Given target integer cell size `c = clamp(target_cell_px, 8, 512)`:
```text
cols   = max(1, floor(usable_w / c))
rows   = max(1, floor(usable_h / c))
grid_w = cols * c
grid_h = rows * c
origin_x = usable_left + floor((usable_w - grid_w) / 2)
origin_y = usable_top  + floor((usable_h - grid_h) / 2)
```
Margin symmetry invariant: `|(origin_x - usable_left) - (usable_right - (origin_x + grid_w))| <= 1` (and identically for vertical margins).

Stroke snapping:
- 1 px (odd) hairline: center at `floor(coord) + 0.5` -> exact pixel index `floor(coord) as usize`.
- 2 px (even) major/border line: aligned strictly to integer pixel boundaries `[coord - 1, coord]`.

## 4. EDID Sanity Guard & True 1:1 Physical Scale
- Compute `ppi_x = width_px / (edid_width_mm / 25.4)`, `ppi_y = height_px / (edid_height_mm / 25.4)`.
- Reject EDID if:
  - `width_mm` or `height_mm` is missing, non-finite, or `<= 0`.
  - `ppi_x` or `ppi_y` is outside `40.0..=600.0`.
  - Aspect ratio divergence `|(px_aspect - mm_aspect) / max(px_aspect, mm_aspect)| > 0.25` (catches `160x90 mm` aspect-only stubs on 4K displays).
- Fallback priority: saved ISO/IEC 7810 ID-1 Credit-Card calibration (`85.60 mm x 53.98 mm`: `px_per_mm = card_width_px / 85.60`) -> explicit `dpi_override` -> `96.0 * scale_factor`.
- In Physical 1:1 mode:
  - Metric major cell: `10.0 * px_per_mm` (minor `5.0 * px_per_mm`, edge micro-ticks `1.0 * px_per_mm`).
  - Imperial major cell: `25.4 * px_per_mm` (minor `12.7 * px_per_mm`, edge micro-ticks `3.175 * px_per_mm`).

## 5. OLED Lissajous Pixel Shift
- Disabled (`(0, 0)`) when `reduced_motion || low_power_mode || !oled_shift.enabled`.
- Bucket `t = floor(timestamp_secs / interval_secs)` (default 1800 s = 30 min).
- Orbit: `dx = round(max_shift * sin(t * 0.61803398875 * 2*pi))`, `dy = round(max_shift * sin(t * 1.0 * 2*pi + pi/3))`.
- Clamped to `[-min(max_shift, margin_slack), +min(max_shift, margin_slack)]` where `max_shift` is clamped to `0..=6`.

## 6. Solar Sync Curve
- Purely analytical (zero GPS, zero network): given `latitude_deg` (`-66.5..=66.5`), `tz_offset_minutes`, and `bucket = timestamp_secs / interval_secs` (default 900–1800 s):
  - Compute local solar hour angle `H` and approximate declination `delta` from day-of-year.
  - Derive shadow azimuth, elevation factor, and warm/cool ambient tint interpolation.

## 7. Procedural Blue-Noise Grain & Fused Shadow + Bayer Dithering
- **Grain (`256x256` tile):** Seeded SplitMix64 toroidal repulsion/high-pass micro-grain stored in `OnceLock`, blended at `0.0..=0.04` opacity in linear sRGB space and tiled across rows with `copy_from_slice` + `rayon`.
- **Shadow Profiles:**
  - `WindowBlinds`: separable `cos(theta) * x + sin(theta) * y` mapped via 1024-entry penumbra LUT.
  - `BotanicalCanopy`: layered deterministic organic ellipse occlusion evaluated & box/Gaussian-blurred at `256x144`, bilinearly upsampled per row.
  - `StudioVignette`: separable `dx^2 + dy^2` radial edge falloff.
- **Ordered Dithering:** `8x8` Bayer matrix applying `±0.5/255` threshold offset fused directly into the shadow row pass.
