#![forbid(unsafe_code)]

//! Golden-image regression suite across the 12 canonical GridMat aspect-ratio profiles
//! (SPEC.md Section 7.2.1), plus fractional-DPI crisp hairline sharpness verification.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};

use cuttingmat_core::{
    render, render_if_changed, state_hash_hex, AlignmentMode, DisplayGeometry, GridLayout,
    GridVariant, MatConfig, PaletteId, RenderDecision, RulerPlacement, RuntimeState, SafeInsets,
    VisualMode,
};
use serde::{Deserialize, Serialize};
use tempfile::Builder;

#[derive(Debug, Clone, Copy)]
struct CanonicalProfile {
    name: &'static str,
    width_px: u32,
    height_px: u32,
    scale_factor: f32,
    safe_insets: SafeInsets,
}

const CANONICAL_PROFILES: [CanonicalProfile; 12] = [
    CanonicalProfile {
        name: "super_ultrawide_32_9",
        width_px: 7680,
        height_px: 2160,
        scale_factor: 1.0,
        safe_insets: SafeInsets {
            top: 0,
            right: 0,
            bottom: 0,
            left: 0,
        },
    },
    CanonicalProfile {
        name: "ultrawide_5k2k_21_9",
        width_px: 5160,
        height_px: 2160,
        scale_factor: 1.0,
        safe_insets: SafeInsets {
            top: 0,
            right: 0,
            bottom: 0,
            left: 0,
        },
    },
    CanonicalProfile {
        name: "desktop_4k_16_9_150",
        width_px: 3840,
        height_px: 2160,
        scale_factor: 1.5,
        safe_insets: SafeInsets {
            top: 0,
            right: 0,
            bottom: 72,
            left: 0,
        },
    },
    CanonicalProfile {
        name: "widescreen_16_10",
        width_px: 3840,
        height_px: 2482,
        scale_factor: 2.0,
        safe_insets: SafeInsets {
            top: 0,
            right: 0,
            bottom: 0,
            left: 0,
        },
    },
    CanonicalProfile {
        name: "macbook_notch_16_10",
        width_px: 2560,
        height_px: 1600,
        scale_factor: 2.0,
        safe_insets: SafeInsets {
            top: 64,
            right: 0,
            bottom: 96,
            left: 0,
        },
    },
    CanonicalProfile {
        name: "laptop_3_2",
        width_px: 2256,
        height_px: 1504,
        scale_factor: 1.5,
        safe_insets: SafeInsets {
            top: 0,
            right: 0,
            bottom: 72,
            left: 0,
        },
    },
    CanonicalProfile {
        name: "portrait_9_16",
        width_px: 1080,
        height_px: 1920,
        scale_factor: 1.0,
        safe_insets: SafeInsets {
            top: 0,
            right: 0,
            bottom: 0,
            left: 0,
        },
    },
    CanonicalProfile {
        name: "ipad_4_3",
        width_px: 2732,
        height_px: 2048,
        scale_factor: 2.0,
        safe_insets: SafeInsets {
            top: 48,
            right: 0,
            bottom: 40,
            left: 0,
        },
    },
    CanonicalProfile {
        name: "iphone_dynamic_island",
        width_px: 1320,
        height_px: 2868,
        scale_factor: 3.0,
        safe_insets: SafeInsets {
            top: 177,
            right: 0,
            bottom: 102,
            left: 0,
        },
    },
    CanonicalProfile {
        name: "android_20_9",
        width_px: 1080,
        height_px: 2400,
        scale_factor: 2.625,
        safe_insets: SafeInsets {
            top: 112,
            right: 0,
            bottom: 63,
            left: 0,
        },
    },
    CanonicalProfile {
        name: "foldable_inner",
        width_px: 2208,
        height_px: 1768,
        scale_factor: 2.625,
        safe_insets: SafeInsets {
            top: 72,
            right: 0,
            bottom: 48,
            left: 0,
        },
    },
    CanonicalProfile {
        name: "foldable_cover",
        width_px: 904,
        height_px: 2316,
        scale_factor: 2.625,
        safe_insets: SafeInsets {
            top: 96,
            right: 0,
            bottom: 48,
            left: 0,
        },
    },
];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
struct ManifestRect {
    x: u32,
    y: u32,
    width: u32,
    height: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
struct ManifestInsets {
    top: u32,
    right: u32,
    bottom: u32,
    left: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
struct ManifestProfile {
    name: String,
    width_px: u32,
    height_px: u32,
    scale_factor: f32,
    safe_insets: ManifestInsets,
    grid_rect: ManifestRect,
    cols: u32,
    rows: u32,
    cell_px_x: u32,
    cell_px_y: u32,
    margin_left: u32,
    margin_right: u32,
    margin_top: u32,
    margin_bottom: u32,
    state_hash: String,
    pixel_hash: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct GoldenManifest {
    version: u32,
    generator: String,
    profiles: Vec<ManifestProfile>,
}

fn manifest_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("tests")
        .join("golden")
        .join("manifest.json")
}

fn golden_config() -> MatConfig {
    let mut cfg = MatConfig {
        visual_mode: VisualMode::Flat,
        palette: PaletteId::ClassicCraftGreen,
        alignment_mode: AlignmentMode::PixelPerfectSymmetric,
        grid_variant: GridVariant::Lines,
        ruler_placement: RulerPlacement::AllFour,
        show_micro_ticks: true,
        show_angle_guides: true,
        show_center_crosshair: true,
        target_cell_px: 64,
        grain_opacity: 0.0,
        debug_overlay: false,
        ..MatConfig::default()
    };
    cfg.oled_shift.enabled = false;
    cfg.solar_sync.enabled = false;
    cfg.clamped()
}

fn golden_runtime() -> RuntimeState {
    RuntimeState {
        os_dark_mode: false,
        timestamp_secs: 0,
        reduced_motion: true,
        low_power_mode: false,
    }
}

fn build_display(profile: CanonicalProfile) -> DisplayGeometry {
    let mut display = DisplayGeometry::new(profile.name, profile.width_px, profile.height_px);
    display.scale_factor = profile.scale_factor;
    display.safe_insets = profile.safe_insets;
    display
}

fn assert_layout_invariants(
    profile: CanonicalProfile,
    display: &DisplayGeometry,
    layout: &GridLayout,
) {
    let lr_diff = (layout.margin_left as i64 - layout.margin_right as i64).abs();
    let tb_diff = (layout.margin_top as i64 - layout.margin_bottom as i64).abs();
    assert!(
        lr_diff <= 1,
        "{}: horizontal margins asymmetric: left={} right={} (diff={})",
        profile.name,
        layout.margin_left,
        layout.margin_right,
        lr_diff
    );
    assert!(
        tb_diff <= 1,
        "{}: vertical margins asymmetric: top={} bottom={} (diff={})",
        profile.name,
        layout.margin_top,
        layout.margin_bottom,
        tb_diff
    );

    let g = &layout.grid_rect;
    let right_limit = display.width_px.saturating_sub(display.safe_insets.right);
    let bottom_limit = display.height_px.saturating_sub(display.safe_insets.bottom);
    assert!(
        g.width > 0 && g.height > 0,
        "{}: grid_rect must be non-empty: {:?}",
        profile.name,
        g
    );
    assert!(
        g.x >= display.safe_insets.left,
        "{}: grid_rect.x ({}) intrudes into safe_insets.left ({})",
        profile.name,
        g.x,
        display.safe_insets.left
    );
    assert!(
        g.y >= display.safe_insets.top,
        "{}: grid_rect.y ({}) intrudes into safe_insets.top ({})",
        profile.name,
        g.y,
        display.safe_insets.top
    );
    assert!(
        g.x.saturating_add(g.width) <= right_limit,
        "{}: grid_rect right edge ({}) intrudes into safe_insets.right (limit {})",
        profile.name,
        g.x.saturating_add(g.width),
        right_limit
    );
    assert!(
        g.y.saturating_add(g.height) <= bottom_limit,
        "{}: grid_rect bottom edge ({}) intrudes into safe_insets.bottom (limit {})",
        profile.name,
        g.y.saturating_add(g.height),
        bottom_limit
    );
}

fn atomic_write_manifest(path: &Path, manifest: &GoldenManifest) {
    let parent = path
        .parent()
        .expect("manifest path must have parent directory");
    std::fs::create_dir_all(parent).expect("failed to create tests/golden directory");
    if let Ok(meta) = std::fs::symlink_metadata(path) {
        assert!(
            !meta.file_type().is_symlink(),
            "refusing to overwrite symlink manifest target: {}",
            path.display()
        );
    }

    let json = serde_json::to_vec_pretty(manifest).expect("failed to serialize manifest");
    let mut tmp = Builder::new()
        .prefix(".manifest-")
        .suffix(".tmp")
        .tempfile_in(parent)
        .expect("failed to create temp file for manifest");
    tmp.write_all(&json)
        .expect("failed to write manifest bytes");
    tmp.write_all(b"\n")
        .expect("failed to write trailing newline");
    tmp.flush().expect("failed to flush manifest");
    tmp.as_file().sync_all().expect("failed to sync manifest");

    if let Ok(meta) = std::fs::symlink_metadata(path) {
        assert!(
            !meta.file_type().is_symlink(),
            "refusing to persist manifest over symlink target: {}",
            path.display()
        );
    }
    tmp.persist(path)
        .expect("failed to persist manifest atomically");
}

#[test]
fn golden_12_canonical_profiles() {
    let cfg = golden_config();
    let runtime = golden_runtime();
    let mut generated = Vec::with_capacity(CANONICAL_PROFILES.len());

    for profile in CANONICAL_PROFILES {
        let display = build_display(profile);
        let expected_len = (profile.width_px as usize)
            .checked_mul(profile.height_px as usize)
            .and_then(|px| px.checked_mul(4))
            .expect("canonical profile byte size overflow");

        let first = render(&display, &cfg, &runtime)
            .unwrap_or_else(|e| panic!("{}: first render failed: {e}", profile.name));
        assert_eq!(
            first.width_px, profile.width_px,
            "{}: width mismatch",
            profile.name
        );
        assert_eq!(
            first.height_px, profile.height_px,
            "{}: height mismatch",
            profile.name
        );
        assert_eq!(
            first.rgba_pixels.len(),
            expected_len,
            "{}: RGBA buffer size mismatch",
            profile.name
        );

        assert_layout_invariants(profile, &display, &first.layout);

        // Deterministic second render check.
        let second = render(&display, &cfg, &runtime)
            .unwrap_or_else(|e| panic!("{}: second render failed: {e}", profile.name));
        assert_eq!(
            first.state_hash, second.state_hash,
            "{}: non-deterministic state_hash",
            profile.name
        );
        assert_eq!(
            first.rgba_pixels, second.rgba_pixels,
            "{}: non-deterministic RGBA output",
            profile.name
        );

        // Hash short-circuit check.
        let decision = render_if_changed(&display, &cfg, &runtime, Some(first.state_hash))
            .unwrap_or_else(|e| panic!("{}: render_if_changed failed: {e}", profile.name));
        match decision {
            RenderDecision::Unchanged { state_hash } => {
                assert_eq!(
                    state_hash, first.state_hash,
                    "{}: unchanged hash mismatch",
                    profile.name
                );
            }
            RenderDecision::Rendered(_) => {
                panic!(
                    "{}: render_if_changed should have returned Unchanged",
                    profile.name
                );
            }
        }

        let pixel_hash = blake3::hash(&first.rgba_pixels).to_hex().to_string();
        let entry = ManifestProfile {
            name: profile.name.to_string(),
            width_px: profile.width_px,
            height_px: profile.height_px,
            scale_factor: profile.scale_factor,
            safe_insets: ManifestInsets {
                top: profile.safe_insets.top,
                right: profile.safe_insets.right,
                bottom: profile.safe_insets.bottom,
                left: profile.safe_insets.left,
            },
            grid_rect: ManifestRect {
                x: first.layout.grid_rect.x,
                y: first.layout.grid_rect.y,
                width: first.layout.grid_rect.width,
                height: first.layout.grid_rect.height,
            },
            cols: first.layout.cols,
            rows: first.layout.rows,
            cell_px_x: first.layout.cell_px_x,
            cell_px_y: first.layout.cell_px_y,
            margin_left: first.layout.margin_left,
            margin_right: first.layout.margin_right,
            margin_top: first.layout.margin_top,
            margin_bottom: first.layout.margin_bottom,
            state_hash: state_hash_hex(&first.state_hash),
            pixel_hash,
        };
        println!(
            "OK {:<22} {}x{} @{:<5} grid={}x{} cell={}x{} margins=({},{},{},{}) state={}",
            entry.name,
            entry.width_px,
            entry.height_px,
            entry.scale_factor,
            entry.cols,
            entry.rows,
            entry.cell_px_x,
            entry.cell_px_y,
            entry.margin_left,
            entry.margin_right,
            entry.margin_top,
            entry.margin_bottom,
            &entry.state_hash[..12],
        );
        generated.push(entry);
    }

    assert_eq!(generated.len(), 12);

    let path = manifest_path();
    let update_requested = std::env::var("UPDATE_GOLDEN").ok().as_deref() == Some("1");
    if update_requested || !path.exists() {
        let manifest = GoldenManifest {
            version: 1,
            generator: "cuttingmat-core::golden_suite".to_string(),
            profiles: generated,
        };
        atomic_write_manifest(&path, &manifest);
        println!("Updated golden manifest at {}", path.display());
    } else {
        let raw = std::fs::read(&path)
            .unwrap_or_else(|e| panic!("failed to read {}: {e}", path.display()));
        let existing: GoldenManifest = serde_json::from_slice(&raw)
            .unwrap_or_else(|e| panic!("failed to parse {}: {e}", path.display()));
        assert_eq!(
            existing.profiles.len(),
            CANONICAL_PROFILES.len(),
            "golden manifest must contain exactly 12 profiles"
        );

        let expected_by_name: BTreeMap<&str, &ManifestProfile> = existing
            .profiles
            .iter()
            .map(|p| (p.name.as_str(), p))
            .collect();

        for actual in &generated {
            let expected = expected_by_name
                .get(actual.name.as_str())
                .unwrap_or_else(|| panic!("missing profile {} in golden manifest", actual.name));
            assert_eq!(
                actual.state_hash, expected.state_hash,
                "{}: state_hash drift (set UPDATE_GOLDEN=1 if intentional)",
                actual.name
            );
            assert_eq!(
                actual.pixel_hash, expected.pixel_hash,
                "{}: pixel_hash drift (set UPDATE_GOLDEN=1 if intentional)",
                actual.name
            );
            assert_eq!(
                actual.grid_rect, expected.grid_rect,
                "{}: grid_rect drift",
                actual.name
            );
        }
    }
}

fn pixel_at(rgba: &[u8], width: u32, x: u32, y: u32) -> [u8; 4] {
    let idx = ((y as usize) * (width as usize) + (x as usize)) * 4;
    [rgba[idx], rgba[idx + 1], rgba[idx + 2], rgba[idx + 3]]
}

fn assert_crisp_runs(axis_label: &str, scale: f32, samples: &[[u8; 4]], bg: [u8; 4]) {
    let mut i = 0usize;
    let mut line_count = 0usize;
    while i < samples.len() {
        if samples[i] == bg {
            i += 1;
            continue;
        }
        let start = i;
        let run_color = samples[i];
        while i < samples.len() && samples[i] != bg {
            assert_eq!(
                samples[i], run_color,
                "scale={scale} {axis_label}: anti-aliased multi-tone bleed detected inside line run at offset {i} (start={start}): {:?} vs {:?}",
                samples[i], run_color
            );
            i += 1;
        }
        let run_len = i - start;
        assert!(
            (1..=2).contains(&run_len),
            "scale={scale} {axis_label}: line run width {run_len} at offset {start} exceeds crisp 1..=2 px integer span (fuzzy bleed)"
        );
        // Ensure pixels flanking the span are exact flat background (if within slice).
        if start > 0 {
            assert_eq!(
                samples[start - 1],
                bg,
                "scale={scale} {axis_label}: left/top neighbor of line at {start} is not clean bg"
            );
        }
        if i < samples.len() {
            assert_eq!(
                samples[i], bg,
                "scale={scale} {axis_label}: right/bottom neighbor of line at {i} is not clean bg"
            );
        }
        line_count += 1;
    }
    assert!(
        line_count >= 2,
        "scale={scale} {axis_label}: expected at least 2 interior grid lines, saw {line_count}"
    );
}

#[test]
fn fractional_dpi_crisp_hairlines() {
    let scales = [1.0_f32, 1.25, 1.5, 1.75, 2.0];
    let mut cfg = MatConfig {
        visual_mode: VisualMode::Flat,
        grain_opacity: 0.0,
        show_angle_guides: false,
        show_center_crosshair: false,
        show_micro_ticks: false,
        ruler_placement: RulerPlacement::None,
        paper_guides: Vec::new(),
        corner_stamp: None,
        alignment_mode: AlignmentMode::PixelPerfectSymmetric,
        grid_variant: GridVariant::Lines,
        target_cell_px: 64,
        debug_overlay: false,
        ..MatConfig::default()
    };
    cfg.oled_shift.enabled = false;
    cfg.solar_sync.enabled = false;
    let cfg = cfg.clamped();
    let runtime = golden_runtime();

    for scale in scales {
        let mut display = DisplayGeometry::new(format!("dpi-test-{scale}"), 1280, 720);
        display.scale_factor = scale;

        let out = render(&display, &cfg, &runtime)
            .unwrap_or_else(|e| panic!("scale={scale}: render failed: {e}"));
        let g = out.layout.grid_rect;
        assert!(
            g.width >= 200 && g.height >= 200,
            "scale={scale}: grid too small"
        );

        // Sample flat interior background offset away from edges, half-cell, and quarter-cell lines.
        let sample_x = g.x + 11;
        let sample_y = g.y + 11;
        let bg = pixel_at(&out.rgba_pixels, out.width_px, sample_x, sample_y);
        let bg_check = pixel_at(&out.rgba_pixels, out.width_px, sample_x + 2, sample_y + 2);
        assert_eq!(
            bg, bg_check,
            "scale={scale}: sampled interior background is not uniform flat color"
        );

        // Scan horizontal slice strictly inside outer borders to check vertical grid lines.
        let x_start = g.x + 6;
        let x_end = g.x + g.width - 6;
        let h_slice: Vec<[u8; 4]> = (x_start..x_end)
            .map(|x| pixel_at(&out.rgba_pixels, out.width_px, x, sample_y))
            .collect();
        assert_crisp_runs("horizontal-scan(vertical-lines)", scale, &h_slice, bg);

        // Scan vertical slice strictly inside outer borders to check horizontal grid lines.
        let y_start = g.y + 6;
        let y_end = g.y + g.height - 6;
        let v_slice: Vec<[u8; 4]> = (y_start..y_end)
            .map(|y| pixel_at(&out.rgba_pixels, out.width_px, sample_x, y))
            .collect();
        assert_crisp_runs("vertical-scan(horizontal-lines)", scale, &v_slice, bg);
    }
}
