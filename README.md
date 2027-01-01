# GridMat

**100% offline-first, open-source procedural Cutting Mat wallpaper engine for Windows, macOS, Linux, Android, and iOS.**

Unlike static raster wallpaper packs that stretch, crop, blur, or misalign across non-standard aspect ratios, fractional DPI scaling, portrait monitors, notches, foldables, or multi-monitor setups, **GridMat mathematically synthesizes every pixel natively for each display** and automatically re-syncs whenever display geometry changes.

Dual-licensed **MIT OR Apache-2.0**. Zero copyrighted asset reuse — all grid lines, rulers, angle guides, matte PVC blue-noise grain, and dimensional shadows are generated mathematically at runtime using Rust and SIL OFL 1.1 typography (`JetBrains Mono`).

---

## Visual Gallery

All images below are **real lossless renders** produced directly by `target/release/gridmat.exe render` with zero post-processing.

| Centered Glassmorphism Live-Update HUD (Swiss Style 1 · Vermilion) | Swiss Calendar Style 2 (Obsidian Accent · Diagonal Dappled Shadow) |
| :---: | :---: |
| ![Centered Glassmorphism HUD over Swiss Vermilion Style 1](docs/visuals/glass_hud_center_popup.png) | ![Swiss Calendar Style 2 Obsidian Accent](docs/visuals/swiss_style2_obsidian.png) |

| Hybrid Mode + OLED Black + Glassmorphism HUD | Mobile Portrait + Lock-Screen Safe Area + Glass HUD |
| :---: | :---: |
| ![Hybrid Mode OLED Black with Centered Glassmorphism HUD](docs/visuals/swiss_hybrid_oled.png) | ![Mobile Portrait Forest Green with Centered Glassmorphism HUD](docs/visuals/mobile_portrait_glass_hud.png) |

---

## Features

- **Visual Modes:** Flat / Light Mode (clean grid), Dimensional Full-Shadow Mode (`WindowBlinds`, `BotanicalCanopy`, `StudioVignette`, `DiagonalDappled`), **Swiss Typographic Calendar Engine** (`Style 1` Geometric Crop, `Style 2` Editorial Ruled, `Portrait` Mobile w/ hyphenated month & clock safe area, `Foldable` Tablet), and **Hybrid Mode** (cutting mat rulers + Swiss calendar overlay), plus opt-in analytical Solar Sync (zero GPS, zero network).
- **Centered Transparent Glassmorphism Live-Update HUD:** Whenever a setting, palette, mode, or wallpaper updates, GridMat automatically displays a frosted glassmorphism popup centered on the display with 3-pass separable backdrop blur, specular rim, palette orb, and live render latency — native Win32 `UpdateLayeredWindow` layered click-through popup on Windows, frameless transparent `--hud-auto` overlay on macOS/Linux, centered `AnimatedVisibility` Compose card on Android, and `.ultraThinMaterial` overlay on iOS.
- **Zero-History Cache Pruning:** After every successful wallpaper update or config save, GridMat immediately prunes superseded `mat_*.png`/`.bmp`, `.tmp_*`, `.gridmat-*`, and stale `.bak` files from its private `0700` cache so previous wallpaper versions never accumulate on disk.
- **Tactile Surface Texture:** Cached `256×256` seamless toroidal blue-noise micro-grain (`0.0–4.0%` opacity) + `8×8` Bayer ordered dithering.
- **Precision Cutting Mat Geometry:** Major/minor hierarchy, edge micro-ticks, line/crosshair/dot variants, metric (cm/mm) & imperial (inches) rulers with adaptive label skipping, 30°/45°/60° diagonal guides, dashed print guides (`A4`, `A5`, `A6`, `US Letter`, `16:9`, `4:3`), center crosshairs, and corner metadata stamp.
- **Curated Palettes + Custom Hex:** `ClassicCraftGreen`, `MatteCharcoal`, `WarmStudioCream`, `DraftingSlateBlue`, `TerracottaClay`, `SwissVermilion`, `SwissForestGreen`, `SwissObsidianAccent`, `SwissOledBlack`, custom `#RRGGBB`/`#RRGGBBAA`, and `AutoOs` light/dark sync.
- **Dual Alignment Modes:**
  - *Pixel-Perfect Symmetric* (default): exact `floor(x) + 0.5` hairline snapping, equal outer margins within `≤ 1 px`, zero subpixel blur at `100% / 125% / 150% / 175% / 200%` scaling.
  - *True 1:1 Physical Scale*: queries EDID physical dimensions with strict sanity guards (`40..=600 PPI`, `≤ 25%` aspect divergence) and ISO/IEC 7810 ID-1 credit-card calibration fallback (`85.60 × 53.98 mm`).
- **OS Safe-Area & OLED Safety:** Respects Windows taskbar, macOS Menu Bar/Dock/Notch, Linux `_NET_WORKAREA`, Android system bars/cutouts, and iOS Lock Screen clock/Dynamic Island; Lissajous OLED pixel-shift protection (`±2..=±6 px`), automatically paused under `reduced_motion` or Low Power Mode.
- **Desktop Settings & 1:1 Calibration Instrument (`--settings`):** Minimal matte-graphite two-column native `eframe`/`egui` configurator (`Theme | Layout | Grid | Calibrate`) with solid color swatches, embedded `JetBrains Mono` readouts, frameless live preview (`Fit | 100% | Shadow`), and an interactive ISO/IEC 7810 ID-1 (`85.60 × 53.98 mm`) drafting calibration outline with dual `cm`/`in` scale bar over the dimmed live wallpaper.
- **Unbreakable Auto-Display & Midnight Sync:** Event-driven OS listeners (zero polling) including midnight rollover, sleep/wake, timezone changes, and live `%APPDATA%\GridMat` config watching; `250 ms` trailing debounce coalescing; `blake3` state short-circuiting; atomic `tempfile_in -> sync_all -> persist` writes in `0700` private caches; and 3-attempt exponential retry backoff (`500 ms`, `1500 ms`, `3000 ms`).

---

## Verified Performance & Resource Budgets

Measured solo on Windows x86_64 release builds (`opt-level = 3`, `lto = "thin"`, `strip = "symbols"`) after surface-tile caching, canopy-field caching, pre-clamped glyph blitting, and Rayon parallel BMP encoding:

| Metric | Measured (Median) | Previous Baseline | Budget | Status |
| :--- | :--- | :--- | :--- | :--- |
| `1920×1080` Flat render | `6.08 ms` | — | — | INFO |
| `2560×1440` Flat render | `5.04 ms` | — | — | INFO |
| `3840×2160` Flat render | `7.12 ms` | `13.44 ms` | `≤ 25.00 ms` | PASS |
| `3840×2160` Full-Shadow `WindowBlinds` | `13.66 ms` | `30.00 ms` | `≤ 60.00 ms` | PASS |
| `3840×2160` Full-Shadow `BotanicalCanopy` | `13.88 ms` | `34.27 ms` | `≤ 60.00 ms` | PASS |
| `3840×2160` Full-Shadow `StudioVignette` | `13.48 ms` | `28.72 ms` | `≤ 60.00 ms` | PASS |
| `3840×2160` Swiss Calendar `DiagonalDappled` | `18.18 ms` | `48.11 ms` | `≤ 60.00 ms` | PASS |
| `3840×2160` `blake3` cache hit | `0.0009 ms` | `0.0018 ms` | `≤ 0.05 ms` | PASS |
| `7680×2160` (32:9) Flat render | `13.94 ms` | — | — | INFO |
| Stripped `gridmat.exe` CLI binary | `2.82 MiB` | — | — | PASS |
| Stripped `cuttingmat-desktop.exe` binary | `9.00 MiB` | — | — | PASS |

---

## Monorepo Layout

```text
crates/cuttingmat-core/     # Pure safe Rust renderer (#![forbid(unsafe_code)])
crates/cuttingmat-cli/      # Headless CLI (render, diag --export, bench, palettes)
crates/cuttingmat-desktop/  # Event-driven daemon, OS adapters, process-split egui configurator
crates/cuttingmat-ffi/      # UniFFI 0.33 bridge for Android & iOS
mobile/android/             # Zero-loop Kotlin WallpaperService + Jetpack Compose configurator
mobile/ios/                 # SwiftUI configurator + AppIntents Shortcuts bridge
tests/golden/               # 12 canonical aspect-ratio manifest & docs
tests/chaos/                # Fault-injection & display-storm documentation
scripts/                    # Security audit, golden-image, chaos, calendar & packaging scripts
packaging/                  # Native Windows (.wxs/.cs), macOS (.dmg/.pkg), Linux (AppImage), iOS (.ipa)
releases/                   # Ready-to-install packages & SHA256SUMS.txt
store/                      # Google Play Store & Apple App Store launch kits & graphics
```

---

## Quickstart

### CLI Renderer & Forensics

```bash
# Render a 4K Classic Craft Green cutting mat with soft blinds shadow
cargo run --release -p cuttingmat-cli -- render \
  --width 3840 --height 2160 --scale 1.5 --safe-bottom 72 \
  --mode shadow --shadow-profile blinds --palette green \
  --output out.png

# Render a Swiss Typographic Calendar with centered glassmorphism HUD preview
cargo run --release -p cuttingmat-cli -- render \
  --width 1280 --height 720 --app-mode swiss-calendar --calendar-style style1 \
  --mode shadow --shadow-profile diagonal-dappled --palette swiss-vermilion \
  --today-highlight --hud-preview --output swiss_hud.png

# List curated palettes
cargo run --release -p cuttingmat-cli -- palettes

# Run performance budget benchmarks
cargo run --release -p cuttingmat-cli -- bench --assert-budgets

# Export sanitized diagnostics bundle (JSON or ZIP, zero PII)
cargo run --release -p cuttingmat-cli -- diag --export diag.zip
```

### Desktop Daemon & Configurator

```bash
# Start resident event-driven display-sync daemon (no OpenGL/Mesa loaded, < 10 MiB RSS)
cargo run --release -p cuttingmat-desktop -- --daemon

# Open lightweight native egui settings & credit-card calibration window
cargo run --release -p cuttingmat-desktop -- --settings

# Trigger standalone frameless transparent glassmorphism HUD popup
cargo run --release -p cuttingmat-desktop -- --hud-auto
```

Platform backends:
- **Windows 10/11:** Native system tray on dedicated `HWND_MESSAGE` pump (`WM_DISPLAYCHANGE`, `WM_DPICHANGED`, `WM_SETTINGCHANGE` w/ `SPI_SETWORKAREA` + `AppsUseLightTheme` dark-mode sync, `WM_POWERBROADCAST`, `WTSRegisterSessionNotification` unlock, `TaskbarCreated`), Registry VESA EDID parser, and per-monitor `IDesktopWallpaper::SetWallpaper` targeting with `DWPOS_CENTER`.
- **macOS 13+:** Dock-less accessory menu-bar tray (`NSStatusItem`), `CGDisplayRegisterReconfigurationCallback`, `AppleInterfaceThemeChangedNotification`, `NSWorkspaceDidWakeNotification`, `NSApplicationDidChangeScreenParametersNotification`, per-monitor `NSScreenNumber` matching with Retina `safeAreaInsets`, and `NSWorkspace.setDesktopImageURL` with `_a`/`_b` cache-busting filename rotation.
- **Linux (Wayland & X11):** KSNI system tray (when D-Bus session bus is present), pure-Rust `x11rb` RandR + `_NET_WORKAREA`, `wayland-client` `wl_output`, and shell-free `Command::args` setters (`gsettings`, `swww`/`swaybg`, `plasma-apply-wallpaperimage`, `feh`).

Release artifacts produced by `.github/workflows/release.yml` include Windows `.msi` (WiX v5) & `.zip`, macOS universal `.dmg` & iOS `.xcframework`, Linux `x86_64`/`aarch64` `.AppImage` & `.tar.gz`, Android universal `.apk` (`cargo-ndk` + v2/v3 signing hook), CycloneDX SBOM (`gridmat.cdx.json`), and `SHA256SUMS`.

### Mobile Shells

- **Android (`mobile/android`):** Strictly zero-loop `WallpaperService.Engine` with `DisplayManager.DisplayListener` foldable switching, direct RGBA8888 `Bitmap` copy to `lockHardwareCanvas()`, and zero dangerous permissions (`INTERNET`, storage, location absent).
- **iOS (`mobile/ios`):** SwiftUI configurator + `@available(iOS 17.0, *) RenderCuttingMatIntent` (`AppIntent` + `AppShortcutsProvider`) returning PNG `IntentFile` for Apple Shortcuts `Set Wallpaper Photo` automations, paired with a guided 30-second setup wizard.
- Regenerate UniFFI bindings via `bash scripts/build_xcframework.sh`.

---

## Verification & Quality Gates

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace                                       # 104 passed, 0 failed (1 ignored bench)
python3 scripts/verify_calendar_dates.py
python3 scripts/golden_diff.py --verify
python3 scripts/chaos_edid.py
bash scripts/run_sec_audit.sh # 10/10 STRIDE checks
bash scripts/package_all.sh
```

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT License](LICENSE-MIT) at your option. Embedded `JetBrains Mono` font is licensed under SIL OFL 1.1 (`crates/cuttingmat-core/assets/fonts/OFL-LICENSE.txt`).
