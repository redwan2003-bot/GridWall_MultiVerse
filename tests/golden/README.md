# GridMat Golden-Image Regression Suite

This directory holds the deterministic verification manifest (`manifest.json`) for GridMat's 12 canonical aspect-ratio profiles defined in `SPEC.md` Section 7.2.1.

Raw 4K/8K PNG artifacts are **not** committed to git. Instead, `crates/cuttingmat-core/tests/golden_suite.rs` renders every profile mathematically at test time, verifies geometry and pixel-alignment invariants, and checks both the canonical `blake3` input `state_hash` and the full RGBA output buffer `pixel_hash` against `manifest.json`.

## Canonical 12 Aspect-Ratio Profiles

| # | Profile Name | Resolution (px) | Scale | Safe Insets (T / R / B / L px) | Target Device Class |
| :- | :--- | :--- | :--- | :--- | :--- |
| 1 | `super_ultrawide_32_9` | `7680x2160` | `1.0` | `0 / 0 / 0 / 0` | 32:9 Dual-4K Super Ultrawide |
| 2 | `ultrawide_5k2k_21_9` | `5160x2160` | `1.0` | `0 / 0 / 0 / 0` | 21:9 5K2K Ultrawide |
| 3 | `desktop_4k_16_9_150` | `3840x2160` | `1.5` | `0 / 0 / 72 / 0` | 16:9 4K Desktop @ 150% DPI (taskbar) |
| 4 | `widescreen_16_10` | `3840x2482` | `2.0` | `0 / 0 / 0 / 0` | 16:10 HiDPI Widescreen |
| 5 | `macbook_notch_16_10` | `2560x1600` | `2.0` | `64 / 0 / 96 / 0` | MacBook 16:10 (notch/menu bar + dock) |
| 6 | `laptop_3_2` | `2256x1504` | `1.5` | `0 / 0 / 72 / 0` | 3:2 Laptop (Framework / Surface, taskbar) |
| 7 | `portrait_9_16` | `1080x1920` | `1.0` | `0 / 0 / 0 / 0` | 9:16 Portrait Secondary Monitor |
| 8 | `ipad_4_3` | `2732x2048` | `2.0` | `48 / 0 / 40 / 0` | iPad 4:3 (status bar + home indicator) |
| 9 | `iphone_dynamic_island` | `1320x2868` | `3.0` | `177 / 0 / 102 / 0` | iPhone (Dynamic Island + home indicator) |
| 10 | `android_20_9` | `1080x2400` | `2.625` | `112 / 0 / 63 / 0` | 20:9 Android (cutout + gesture nav) |
| 11 | `foldable_inner` | `2208x1768` | `2.625` | `72 / 0 / 48 / 0` | Foldable Inner Display |
| 12 | `foldable_cover` | `904x2316` | `2.625` | `96 / 0 / 48 / 0` | Foldable Cover Display |

## Verified Invariants

For each profile, `golden_suite.rs` asserts:

1. **Exact RGBA Buffer Size:** `rgba_pixels.len() == width_px * height_px * 4`.
2. **Margin Symmetry:** `|margin_left - margin_right| <= 1` and `|margin_top - margin_bottom| <= 1`.
3. **Safe-Area Clearance:** `grid_rect` lies strictly inside `display.safe_insets`.
4. **Deterministic Reproducibility:** Rendering twice produces identical `blake3` `state_hash` and byte-identical RGBA pixels.
5. **State Short-Circuiting:** Calling `render_if_changed` with the previous `state_hash` returns `RenderDecision::Unchanged`.
6. **Fractional DPI Crisp Hairlines:** Across scale factors `1.0`, `1.25`, `1.5`, `1.75`, and `2.0` (flat mode, zero grain), interior grid lines render as crisp `1..=2 px` integer-aligned spans with zero anti-aliasing gradient bleed into adjacent background pixels.
7. **Manifest Regression Check:** If `tests/golden/manifest.json` exists and `UPDATE_GOLDEN` is not `1`, every profile's `state_hash` and full RGBA `pixel_hash` must match the committed baseline.

## Running & Updating

Verify against the committed golden manifest:

```bash
python3 .agents/skills/debug-forensics-qa/scripts/golden_diff.py --verify
```

Or run the Rust integration test directly:

```bash
cargo test -p cuttingmat-core --test golden_suite -- --nocapture
```

After an **intentional** rendering or layout change, regenerate `tests/golden/manifest.json` and review the diff carefully before committing:

```bash
UPDATE_GOLDEN=1 cargo test -p cuttingmat-core --test golden_suite -- --nocapture
git diff tests/golden/manifest.json
```

If `tests/golden/manifest.json` does not exist yet, running `golden_suite` creates it automatically (via atomic temp-file write + `sync_all()` + `persist()`).
