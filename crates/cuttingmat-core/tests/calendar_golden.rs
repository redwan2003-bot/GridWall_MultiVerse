//! Visual & layout determinism tests for the Swiss Typographic Calendar Engine
//! across all 6 canonical target form factors specified in `SPEC_CALENDAR_ADDITION.md`.

use cuttingmat_core::{
    days_from_civil, render, resolve_calendar_style, AppMode, CalendarStyle, DisplayGeometry,
    MatConfig, PaletteId, ResolvedCalendarStyle, RuntimeState, SafeInsets, ShadowProfile,
    VisualMode, WeekendRule, YearProgressMode,
};

struct TargetFormFactor {
    name: &'static str,
    width: u32,
    height: u32,
    safe_insets: SafeInsets,
    expected_auto: ResolvedCalendarStyle,
}

const TARGETS: [TargetFormFactor; 6] = [
    TargetFormFactor {
        name: "ultrawide_21x9",
        width: 5120,
        height: 2160,
        safe_insets: SafeInsets {
            top: 0,
            right: 0,
            bottom: 48,
            left: 0,
        },
        expected_auto: ResolvedCalendarStyle::Style1GeometricCrop,
    },
    TargetFormFactor {
        name: "studio_5k",
        width: 5120,
        height: 2880,
        safe_insets: SafeInsets {
            top: 0,
            right: 0,
            bottom: 64,
            left: 0,
        },
        expected_auto: ResolvedCalendarStyle::Style1GeometricCrop,
    },
    TargetFormFactor {
        name: "macbook_pro_16",
        width: 3456,
        height: 2234,
        safe_insets: SafeInsets {
            top: 74,
            right: 0,
            bottom: 96,
            left: 0,
        },
        expected_auto: ResolvedCalendarStyle::Style1GeometricCrop,
    },
    TargetFormFactor {
        name: "ipad_tablet",
        width: 2732,
        height: 2248,
        safe_insets: SafeInsets {
            top: 48,
            right: 0,
            bottom: 48,
            left: 0,
        },
        expected_auto: ResolvedCalendarStyle::FoldableTablet,
    },
    TargetFormFactor {
        name: "iphone_portrait",
        width: 1320,
        height: 2868,
        safe_insets: SafeInsets {
            top: 180,
            right: 0,
            bottom: 96,
            left: 0,
        },
        expected_auto: ResolvedCalendarStyle::PortraitMobile,
    },
    TargetFormFactor {
        name: "foldable_duo",
        width: 2670,
        height: 1878,
        safe_insets: SafeInsets {
            top: 32,
            right: 0,
            bottom: 48,
            left: 0,
        },
        expected_auto: ResolvedCalendarStyle::Style1GeometricCrop,
    },
];

#[test]
fn auto_layout_selects_expected_variant_for_all_six_form_factors() {
    for t in &TARGETS {
        let resolved = resolve_calendar_style(CalendarStyle::Auto, t.width, t.height);
        assert_eq!(resolved, t.expected_auto, "form factor {}", t.name);
    }
}

#[test]
fn swiss_calendar_renders_deterministically_across_six_form_factors_and_modes() {
    let jan1_2027 = (days_from_civil(2027, 1, 1) * 86_400 + 36_000) as u64;
    let runtime = RuntimeState {
        os_dark_mode: true,
        timestamp_secs: jan1_2027,
        reduced_motion: true,
        low_power_mode: false,
    };

    for t in &TARGETS {
        // Scale down by 4x for fast deterministic debug-mode pixel verification while preserving exact aspect ratios.
        let mut display = DisplayGeometry::new(t.name, t.width / 4, t.height / 4);
        display.safe_insets = SafeInsets {
            top: t.safe_insets.top / 4,
            right: t.safe_insets.right / 4,
            bottom: t.safe_insets.bottom / 4,
            left: t.safe_insets.left / 4,
        };

        for (style, visual_mode, palette, weekend_rule, highlight) in [
            (
                CalendarStyle::Style1GeometricCrop,
                VisualMode::Flat,
                PaletteId::SwissVermilion,
                WeekendRule::SatSun,
                false,
            ),
            (
                CalendarStyle::Style2EditorialRuled,
                VisualMode::FullShadow,
                PaletteId::SwissForestGreen,
                WeekendRule::FriSat,
                true,
            ),
            (
                CalendarStyle::Auto,
                VisualMode::FullShadow,
                PaletteId::SwissObsidianAccent,
                WeekendRule::SatSun,
                true,
            ),
        ] {
            let mut cfg = MatConfig {
                app_mode: AppMode::SwissCalendar,
                visual_mode,
                shadow_profile: ShadowProfile::DiagonalDappled,
                palette,
                ..MatConfig::default()
            };
            cfg.calendar.style = style;
            cfg.calendar.weekend_rule = weekend_rule;
            cfg.calendar.show_today_highlight = highlight;
            cfg.calendar.progress_mode = YearProgressMode::MonthlyRange;
            cfg.oled_shift.enabled = false;

            let out_a = render(&display, &cfg, &runtime).expect("render A");
            let out_b = render(&display, &cfg, &runtime).expect("render B");
            assert_eq!(
                out_a.state_hash, out_b.state_hash,
                "hash determinism {}",
                t.name
            );
            assert_eq!(
                out_a.rgba_pixels, out_b.rgba_pixels,
                "pixel determinism {}",
                t.name
            );

            // Assert rendered image is not blank (solid single color).
            let first = &out_a.rgba_pixels[..4];
            let has_ink = out_a.rgba_pixels.chunks_exact(4).any(|px| px != first);
            assert!(has_ink, "blank output for {} / {:?}", t.name, style);
        }
        // Assert toggling Live Today Highlight changes both state hash and rendered pixels
        // across every target form factor (including iPad/foldable without date stream).
        let mut base_cfg = MatConfig {
            app_mode: AppMode::SwissCalendar,
            visual_mode: VisualMode::Flat,
            palette: PaletteId::SwissVermilion,
            ..MatConfig::default()
        };
        base_cfg.calendar.style = CalendarStyle::Auto;
        base_cfg.calendar.show_today_highlight = false;
        base_cfg.oled_shift.enabled = false;
        let off_out = render(&display, &base_cfg, &runtime).expect("render today off");

        base_cfg.calendar.show_today_highlight = true;
        let on_out = render(&display, &base_cfg, &runtime).expect("render today on");
        assert_ne!(
            off_out.state_hash, on_out.state_hash,
            "today_highlight must alter state_hash for {}",
            t.name
        );
        assert_ne!(
            off_out.rgba_pixels, on_out.rgba_pixels,
            "today_highlight must alter rendered pixels for {}",
            t.name
        );
    }

    // Verify Hybrid mode renders cleanly over the Cutting Mat frame.
    let hybrid_display = DisplayGeometry::new("hybrid-check", 1280, 720);
    let mut hybrid_cfg = MatConfig {
        app_mode: AppMode::Hybrid,
        palette: PaletteId::SwissOledBlack,
        visual_mode: VisualMode::Flat,
        ..MatConfig::default()
    };
    hybrid_cfg.calendar.style = CalendarStyle::Style2EditorialRuled;
    hybrid_cfg.calendar.show_today_highlight = true;
    let out = render(&hybrid_display, &hybrid_cfg, &runtime).expect("hybrid render");
    assert_eq!(out.rgba_pixels.len(), 1280 * 720 * 4);
}
