# Swiss Grid Ratios & Adaptive Composition Matrix

All dimensions are expressed as ratios of canvas bounds (`width_px`, `height_px`) or short edge (`min_dim = min(width_px, height_px)`), guaranteeing crisp scaling across 21:9, 5K, 16:10, iPad, iPhone, and Foldable Duo without hardcoded raster assets.

## 1. Auto-Adaptive Variant Selection (`aspect = width_px / height_px`)

| Variant | Trigger | Background | Date Stream |
| :--- | :--- | :--- | :--- |
| **Style 1: Geometric Crop** | `aspect >= 1.25` (user choice) | Faint full Swiss grid (12×6 divisions) + oversized cropped geometric numeral/arc bleeding off top-right & bottom-center | Shown bottom-left (5–6 wrapped lines) |
| **Style 2: Editorial Ruled** | `aspect >= 1.25` (user choice) | Faint horizontal ruled lines only (no cropped background shapes) | Shown bottom-left (5 wrapped lines) |
| **Portrait Mobile** | `aspect < 0.78` | Faint horizontal ruled lines or clean matte + optional dappled shadow | **Omitted** to stay uncluttered behind clock/icons |
| **Foldable & Tablet** | `0.78 <= aspect < 1.25` | Faint horizontal ruled lines + optional dappled shadow | Hidden on narrow cover, opt-in toggle on tablet/unfolded |

## 2. Typographic Scale Ratios (Clamped `8.0..=420.0 px`)

- **Desktop Margin (`pad_x`, `pad_y`):** `max(safe_inset, 0.045 * min_dim)` left/right/top; `max(safe_inset.bottom, 24px, 0.04 * min_dim)` bottom.
- **Style 1 (Geometric Crop):**
  - Top metadata (`Issue XX / YYYY`, `X–Y% of the / year complete`): `0.019 * min_dim`
  - Large Month Title (`January`): `0.135 * min_dim` (max width `0.62 * usable_w`)
  - Right-center editorial block (`Begins ... / Ends ...`, `Thirty-One / Days`, `Five / Weekends`, `01- / 2027`): `0.025 * min_dim`
  - Oversized cropped background numeral: `0.78 * height_px` (clamped `<= 420 px` for raster glyph cache safety; oversized vector/stroke shape scales proportionally via `tiny-skia` paths so glyph cache stays strictly `<= 420 px`)
  - Bottom-left inline date stream: `0.0175 * min_dim`, line-height `1.38x`, max width `0.68 * usable_w`
- **Style 2 (Editorial Ruled):**
  - Top 3-column metadata row (`30 Days / 4 Weekends` | `Begins Monday / Ends Tuesday` | `Issue 11 / 2027`): `0.021 * min_dim`
  - Mid-left Month Title: `0.14 * min_dim`
  - Bottom-right upright uncropped month numeral (`11`, `12`): `0.30 * min_dim` (clamped `<= 420 px`)
  - Bottom-left inline date stream: `0.018 * min_dim`, line-height `1.38x`, max width `0.60 * usable_w`
- **Portrait Mobile:**
  - Safe top clearance: `max(safe_insets.top, 0.24 * height_px)` so title never overlaps Lock Screen clock / Dynamic Island
  - Hyphenated month title (`Jan- / uary`, `Dec- / ember`): `0.175 * width_px`, line-height `1.04x`
  - Bottom metadata row: left `31 Days / 5 Weekends`, right `Issue XX / YYYY` at `0.036 * width_px` above `max(safe_insets.bottom, 24px)`
- **Foldable & Tablet:**
  - Compact margin `max(safe_inset, 0.05 * min_dim)`
  - Month title: `0.13 * min_dim`
  - Metadata row: `0.026 * min_dim`

## 3. Canonical Target Form Factors

1. `5120×2160` (21:9 5K2K Ultrawide)
2. `5120×2880` (16:9 5K Studio Display)
3. `3456×2234` (MacBook Pro 16" w/ notch safe area)
4. `2732×2248` (iPad / Square-ish Tablet)
5. `1320×2868` (iPhone w/ Dynamic Island + Lock Screen clock zone)
6. `2670×1878` (Foldable Duo / Unfolded Landscape)
