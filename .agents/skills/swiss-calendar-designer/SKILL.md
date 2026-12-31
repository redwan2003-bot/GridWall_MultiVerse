---
name: swiss-calendar-designer
description: Implements and verifies GridMat's Swiss Typographic Calendar Engine (Style 1 Geometric Crop, Style 2 Editorial Ruled, Portrait Mobile, Foldable/Tablet layouts, hyphenation, inline date-stream wrapping, diagonal dappled shadows, and zero-polling midnight/timezone/wake sync).
---

# Swiss Calendar Designer

Use this skill when working on:
- `crates/cuttingmat-core/src/calendar/` (`math.rs`, `locale.rs`)
- `crates/cuttingmat-core/src/typography/wrap.rs`
- `crates/cuttingmat-core/src/modes/` (`cutting_mat.rs`, `swiss_calendar.rs`)
- Diagonal dappled shadow pass in `crates/cuttingmat-core/src/shadow.rs`
- Midnight/timezone/DST/wake triggers in `cuttingmat-desktop`, `mobile/android`, and `mobile/ios`

## Bundled References & Scripts
- `references/swiss-grid-ratios.md` — typographic scale ratios, safe-area margins, and aspect-ratio thresholds across 21:9, 5K, MacBook, iPad, iPhone, and Foldable Duo.
- `scripts/verify_calendar_dates.py` — cross-verifies `2020–2040` calendar math (day counts, leap-year February, start/end weekdays, `Sat–Sun` and `Fri–Sat` weekend counts, and year-completion percentages) against Python's `calendar` stdlib.

## Mandatory Invariants
1. Preserve 100% backward compatibility with existing Cutting Mat `tests/golden/manifest.json` (`state_hash` and `pixel_hash` MUST remain byte-identical when `app_mode == CuttingMat`).
2. Keep `#![forbid(unsafe_code)]` and zero `unwrap()`/`expect()` in `cuttingmat-core`.
3. Never use `strftime`-style user format strings or request OS calendar/location permissions.
4. Keep 4K (`3840×2160`) calendar render latency `< 60 ms` (flat `< 25 ms`) and idle daemon CPU at `0.0%`.
