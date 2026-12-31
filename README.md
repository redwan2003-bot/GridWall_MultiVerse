# GridMat

**100% offline-first, open-source procedural Cutting Mat wallpaper engine for Windows, macOS, Linux, Android, and iOS.**

Unlike static raster wallpaper packs that stretch, crop, blur, or misalign across non-standard aspect ratios, fractional DPI scaling, portrait monitors, notches, foldables, or multi-monitor setups, **GridMat mathematically synthesizes every pixel natively for each display** and automatically re-syncs whenever display geometry changes.

Dual-licensed **MIT OR Apache-2.0**. Zero copyrighted asset reuse — all grid lines, rulers, angle guides, matte PVC blue-noise grain, and dimensional shadows are generated mathematically at runtime using Rust and SIL OFL 1.1 typography (`JetBrains Mono`).

---

## Features

- **Visual Modes:** Flat / Light Mode (clean grid) and Dimensional Full-Shadow Mode (`WindowBlinds`, `BotanicalCanopy`, `StudioVignette`), plus opt-in analytical Solar Sync (zero GPS, zero network).
- **Tactile Surface Texture:** Seeded `256×256` seamless toroidal blue-noise micro-grain (`0.0–4.0%` opacity) + `8×8` Bayer ordered dithering.
- **Precision Cutting Mat Geometry:** Major/minor hierarchy, edge micro-ticks, line/crosshair/dot variants, metric (cm/mm) & imperial (inches) rulers with adaptive label skipping, 30°/45°/60° diagonal guides, dashed print guides (`A4`, `A5`, `A6`, `US Letter`, `16:9`, `4:3`), center crosshairs, and corner metadata stamp.
- **Curated Palettes + Custom Hex:** `ClassicCraftGreen`, `MatteCharcoal`, `WarmStudioCream`, `DraftingSlateBlue`, `TerracottaClay`, custom `#RRGGBB`/`#RRGGBBAA`, and `AutoOs` light/dark sync.
- **Dual Alignment Modes:**
  - *Pixel-Perfect Symmetric* (default): exact `floor(x) + 0.5` hairline snapping, equal outer margins within `≤ 1 px`, zero subpixel blur at `100% / 125% / 150% / 175% / 200%` scaling.
  - *True 1:1 Physical Scale*: queries EDID physical dimensions with strict sanity guards (`40..=600 PPI`, `≤ 25%` aspect divergence) and ISO/IEC 7810 ID-1 credit-card calibration fallback (`85.60 × 53.98 mm`).
- **OS Safe-Area & OLED Safety:** Respects Windows taskbar, macOS Menu Bar/Dock/Notch, Linux `_NET_WORKAREA`, Android system bars/cutouts, and iOS Lock Screen clock/Dynamic Island; Lissajous OLED pixel-shift protection (`±2..=±6 px`), automatically paused under `reduced_motion` or Low Power Mode.
- **Unbreakable Auto-Display Sync:** Event-driven OS listeners (zero polling), `250 ms` trailing debounce coalescing, `blake3` state short-circuiting, atomic `tempfile_in -> sync_all -> persist` writes in `0700` private caches, and 3-attempt exponential retry backoff (`500 ms`, `1500 ms`, `3000 ms`).

---

## Verified Performance & Resource Budgets

Measured on Linux x86_64 release builds (`opt-level = 3`, `lto = "thin"`, `strip = "symbols"`):

| Metric | Measured | Budget | Status |
| :--- | :--- | :--- | :--- |
| `1920×1080` Flat render (median) | `5.05 ms` | — | INFO |
| `2560×1440` Flat render (median) | `8.52 ms` | — | INFO |
| `3840×2160` Flat render (median) | `18.00 ms` | `≤ 25.00 ms` | PASS |
| `3840×2160` Full-Shadow `WindowBlinds` | `42.89 ms` | `≤ 60.00 ms` | PASS |
| `3840×2160` Full-Shadow `BotanicalCanopy` | `54.40 ms` | `≤ 60.00 ms` | PASS |
| `3840×2160` Full-Shadow `StudioVignette` | `51.17 ms` | `≤ 60.00 ms` | PASS |
| `3840×2160` `blake3` cache hit | `0.0013 ms` | `≤ 0.05 ms` | PASS |
| `7680×2160` (32:9) Flat render | `35.45 ms` | — | INFO |
| Resident daemon idle RAM (`Xvfb`) | `9.22–9.49 MiB` | `< 20 MiB` | PASS |
| Resident daemon steady-state idle CPU | `0.0%` (`0 ticks / 3s`) | `0.0%` | PASS |
| Stripped `gridmat` CLI binary | `2.7 MiB` | — | PASS |
| Stripped `libcuttingmat_ffi.so` shared library | `1.9 MiB` | `< 5 MB` | PASS |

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
.agents/                    # Antigravity scoped rules & 6 specialist skill bundles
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
```

Platform backends:
- **Windows 10/11:** Native system tray on dedicated `HWND_MESSAGE` pump (`WM_DISPLAYCHANGE`, `WM_DPICHANGED`, `WM_SETTINGCHANGE` w/ `SPI_SETWORKAREA` + `AppsUseLightTheme` dark-mode sync, `WM_POWERBROADCAST`, `WTSRegisterSessionNotification` unlock, `TaskbarCreated`), Registry VESA EDID parser, and per-monitor `IDesktopWallpaper::SetWallpaper` targeting with `DWPOS_CENTER`.
- **macOS 13+:** Dock-less accessory menu-bar tray (`NSStatusItem`), `CGDisplayRegisterReconfigurationCallback`, `AppleInterfaceThemeChangedNotification`, `NSWorkspaceDidWakeNotification`, `NSApplicationDidChangeScreenParametersNotification`, per-monitor `NSScreenNumber` matching with Retina `safeAreaInsets`, and `NSWorkspace.setDesktopImageURL` with `_a`/`_b` cache-busting filename rotation.
- **Linux (Wayland & X11):** KSNI system tray (when D-Bus session bus is present), pure-Rust `x11rb` RandR + `_NET_WORKAREA`, `wayland-client` `wl_output`, and shell-free `Command::args` setters (`gsettings`, `swww`/`swaybg`, `plasma-apply-wallpaperimage`, `feh`).

Release artifacts produced by `.github/workflows/release.yml` include Windows `.msi` (WiX v5) & `.zip`, macOS universal `.dmg` & iOS `.xcframework`, Linux `x86_64`/`aarch64` `.AppImage` & `.tar.gz`, Android universal `.apk` (`cargo-ndk` + v2/v3 signing hook), CycloneDX SBOM (`gridmat.cdx.json`), and `SHA256SUMS`.

### Mobile Shells

- **Android (`mobile/android`):** Strictly zero-loop `WallpaperService.Engine` with `DisplayManager.DisplayListener` foldable switching, direct RGBA8888 `Bitmap` copy to `lockHardwareCanvas()`, and zero dangerous permissions (`INTERNET`, storage, location absent).
- **iOS (`mobile/ios`):** SwiftUI configurator + `@available(iOS 17.0, *) RenderCuttingMatIntent` (`AppIntent` + `AppShortcutsProvider`) returning PNG `IntentFile` for Apple Shortcuts `Set Wallpaper Photo` automations, paired with a guided 30-second setup wizard.
- Regenerate UniFFI bindings via `bash .agents/skills/mobile-wallpaper-specialist/scripts/build_xcframework.sh`.

---

## Verification & Quality Gates

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace                                       # 80 passed, 0 failed (1 ignored bench)
python3 .agents/skills/debug-forensics-qa/scripts/golden_diff.py --verify
bash .agents/skills/security-auditor/scripts/run_sec_audit.sh # 10/10 STRIDE checks
bash .agents/skills/release-packaging-ops/scripts/package_all.sh
```

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT License](LICENSE-MIT) at your option. Embedded `JetBrains Mono` font is licensed under SIL OFL 1.1 (`crates/cuttingmat-core/assets/fonts/OFL-LICENSE.txt`).
