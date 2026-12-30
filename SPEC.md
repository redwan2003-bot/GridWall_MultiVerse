# Antigravity Orchestrator Master Specification & Prompt: Open-Source Procedural Cutting Mat Wallpaper Engine

> **Purpose:** Feed this entire specification into the **Google Antigravity Orchestrator** to bootstrap, architect, implement, test, harden, and package a lightweight, open-source, cross-platform (Windows, macOS, Linux, Android, iOS) procedural **Cutting Mat Wallpaper** application with unbreakable, automatic per-display synchronization.

---

# 1. Mission Statement & Clean-Room IP Boundary

## 1.1 Product Vision
Build **GridMat** (working title; renameable), a 100% offline-first, open-source (MIT / Apache-2.0 dual-licensed), ultra-lightweight procedural wallpaper engine inspired by the tactile craft aesthetic of physical self-healing cutting mats and minimalist cutting-mat wallpaper concepts (such as the Robert McCombe x Rad Bali Cutting Mat Wallpaper Pack V1 & V2).

Unlike static wallpaper packs—which ship fixed raster PNGs (32:9, 21:9, 16:9, 16:10, iPad, iPhone, iPhone Duo) that break, crop, blur, or misalign on non-standard aspect ratios, fractional DPI scaling, portrait monitors, foldables, or multi-monitor setups—**GridMat mathematically synthesizes every pixel natively for each connected display** and automatically re-syncs instantaneously whenever display geometry changes.

## 1.2 Strict Clean-Room Intellectual Property Rule
- **Zero copyrighted asset reuse:** Never bundle, copy, trace, or reverse-engineer any raster image, shadow mask, or color file from commercial wallpaper packs.
- **100% procedural synthesis:** All grid geometry, ruler tick marks, angle guides, matte PVC surface grain, and directional shadow overlays must be generated mathematically at runtime from original Rust code and open-licensed typography (e.g., Inter, JetBrains Mono, or Space Grotesk under SIL OFL 1.1).

---

# 2. Macro Forensics: Complete Feature Matrix

Every feature below is mandatory for full functional parity with the cutting-mat wallpaper concept plus engineering upgrades that solve real-world community pain points (portrait 9:16 support, macOS support, OLED burn-in safety, and zero-bloat resource efficiency).

## 2.1 Core Visual Modes (Parity + Procedural Extensions)
1. **Flat / Light Mode (Clean Grid):** Pure, crisp, high-precision cutting mat grid with zero shadows—matching the minimalist flat aesthetic.
2. **Dimensional / Full Shadow Mode:** Procedural soft directional shadows cast across the mat surface for tactile physical depth. Supported shadow profiles:
   - *Window Blinds / Slats* (configurable angle, softness/penumbra, opacity)
   - *Botanical / Foliage Canopy* (procedural layered soft organic occlusion masks)
   - *Subtle Studio Vignette* (soft radial edge falloff)
   - *Optional Solar Sync:* Static by default (0% idle CPU/battery), with an opt-in low-frequency solar-angle mode that updates shadow azimuth every 15–30 minutes based on local sunrise/sunset curve (no GPS required; user selects manual latitude/timezone or static angle).
3. **Tactile Craft Surface Texture:** Procedural, tileable high-frequency matte PVC/rubber micro-grain (blue-noise or simplex micro-grain) blended at 1%–4% opacity so the mat feels physical without introducing banding on 8-bit displays or blur on HiDPI displays.

## 2.2 Precision Cutting Mat Geometry & Layouts
1. **Grid Hierarchy:**
   - Outer heavy border frame with corner registration marks.
   - Major grid lines (10 mm / 1 inch intervals) and minor subdivision lines (5 mm / 1/2 inch, optional 1 mm / 1/8 inch micro-ticks along edges).
   - Optional intersection crosshairs (`+`) or dot-grid variant.
2. **Ruler & Measurement System:**
   - Toggleable **Metric (cm / mm)** or **Imperial (inches)** edge rulers along all four borders or top/left only.
   - Auto-numbered ruler ticks with adaptive label skipping (never overlapping numbers on small/narrow screens).
3. **Technical Guides (Individually Toggleable):**
   - **Angle Guides:** 30°, 45°, 60° diagonal hairlines anchored cleanly to grid intersections.
   - **Center Axis & Crosshair:** Subtle center origin markers.
   - **Paper / Print Size Guides:** Optional dashed outlines for A4, A5, A6, US Letter, or 16:9 / 4:3 framing zones (scaled accurately in Physical 1:1 mode).
   - **Custom Minimal Typography:** Optional subtle corner/edge stamp (e.g., mat dimensions, resolution badge, or custom user label with automatic length-based font scaling).

## 2.3 Color Palettes & Theming
Ship curated, WCAG-tested matte craft palettes plus full custom hex editing:
- **Classic Craft Green** (Olfa-inspired deep matte sage/emerald `#1F4A3C` with warm off-white grid `#E8EFEA`)
- **Matte Charcoal / Obsidian** (`#181A1C` surface, `#3A3F45` minor, `#6B737C` major — ideal for dark mode & OLED)
- **Warm Studio Cream** (`#EAE5DC` surface, `#C8C0B4` minor, `#8F867A` major)
- **Drafting Slate Blue** (`#1E2D3B` surface, `#D5E2EE` grid)
- **Terracotta Clay** (`#6E3B30` surface, `#F1DFD6` grid)
- **Auto OS Dark/Light Theme Sync:** Automatically switches between a user-selected Light Palette and Dark Palette when the OS toggles Dark Mode.

## 2.4 Dual Precision Alignment Modes
1. **Pixel-Perfect Symmetric Mode (Default):**
   - Computes exact integer pixel cell spacing so major/minor lines snap strictly to physical pixel centers (`floor(x) + 0.5` for 1px strokes, exact integers for 2px strokes).
   - Guarantees mathematically symmetric left/right and top/bottom outer margins across any aspect ratio (32:9, 21:9, 16:10, 16:9, 3:2, 4:3, 9:16 portrait, 20:9 mobile, square foldables).
   - Zero subpixel anti-aliasing blur on fractional Windows/Linux scaling (125%, 150%, 175%).
2. **True 1:1 Physical Scale Mode ("Real Desk Ruler"):**
   - Queries physical display dimensions via monitor EDID (`width_mm × height_mm`) on Desktop or `DisplayMetrics.xdpi/ydpi` on Android.
   - Calculates `px_per_mm = width_px / width_mm` so a 10 mm grid cell on screen measures literally 10.0 mm with a physical ruler.
   - **EDID Sanity Guard & Calibration Fallback:** Many monitors report bogus EDID values (e.g., `0×0 mm`, `160×90 mm` aspect-only stubs, or TV overscan). Reject any EDID yielding `< 40 PPI` or `> 600 PPI` and fall back to a one-time interactive **Credit-Card Calibration Slider** (match an on-screen box to a standard ISO/IEC 7810 ID-1 card: `85.60 × 53.98 mm`) saved per monitor ID.

## 2.5 OS Chrome Safe-Area Awareness & OLED Burn-In Protection
- **Safe-Area Insets:** Automatically reads and pads the outer cutting-mat frame away from:
  - Windows Taskbar (bottom, top, left, or right; auto-hide aware)
  - macOS Menu Bar, Dock, and MacBook Notch (`NSScreen.safeAreaInsets`)
  - Linux Wayland/X11 panels (`_NET_WORKAREA` / layer-shell exclusive zones)
  - Android Status Bar, Display Cutout (`DisplayCutout`), and Navigation Bar
  - iOS Lock Screen Clock zone, Dynamic Island, and Home Indicator
- **OLED Pixel Shift Protection (Opt-In, Default On for OLED/Mobile):** Periodically shifts the entire rendered mat by a subtle `±2 to ±6` physical pixel Lissajous/orbital offset (e.g., every 30 minutes or on screen unlock) within the outer margin buffer so static high-contrast grid lines never burn into OLED displays.
- **Reduced Motion & Power Saving:** Respects OS `prefers-reduced-motion` and Battery Saver / Low Power Mode (disables solar shadow transitions and pixel-shift animations when active).

---

# 3. Mathematical & Visual Rendering Engine (`cuttingmat-core`)

## 3.1 Deterministic Render Pipeline
The core engine is a pure, stateless Rust function:
`render(display: DisplayGeometry, config: MatConfig, runtime: RuntimeState) -> Result<RenderOutput, RenderError>`

1. **Input Validation & Bounds Clamping:**
   - Reject `width_px == 0`, `height_px == 0`, or canvas allocations exceeding a hard safety ceiling (e.g., `16384 × 16384` pixels or `> 512 MB` RGBA buffer) to prevent OOM/DoS.
2. **State Fingerprinting (`blake3`):**
   - Hash `(display_geometry, active_config, theme_mode, oled_shift_offset, solar_bucket)`.
   - If the hash matches the last applied state for `display.monitor_id`, short-circuit with `RenderResult::Unchanged` (0 ms work, zero disk writes).
3. **Safe-Area Frame Computation:**
   - Compute `usable_rect = full_rect - safe_insets - user_padding`.
   - In **Symmetric Mode**: solve `cols = floor(usable_width / target_cell_px)` and `rows = floor(usable_height / target_cell_px)`, then center the exact grid `cols * cell_px` by `rows * cell_px` inside `usable_rect` so left/right and top/bottom margins are equal within `≤ 1 px`.
   - In **Physical 1:1 Mode**: `cell_px = 10.0 * px_per_mm` (metric) or `25.4 * px_per_mm` (imperial), snapped to nearest subpixel grid with crisp stroke compensation.
4. **Layered Rasterization (`tiny-skia`):**
   - Layer 0: Base matte background fill (sRGB linear-aware blending).
   - Layer 1: Procedural matte PVC micro-grain (deterministic PRNG seeded per tile, 256×256 seamless blue-noise buffer tiled via SIMD-friendly loop).
   - Layer 2: Minor grid lines & micro-ticks (hairline-snapped `floor(coord) + 0.5`).
   - Layer 3: Angle guides (30°/45°/60° clipped strictly inside the inner mat border).
   - Layer 4: Major grid lines, center crosshairs, and outer double-border frame.
   - Layer 5: Ruler numbers & optional corner metadata stamp (rasterized via `ab_glyph` / `fontdue` with embedded SIL OFL font bytes—zero system font dependency).
   - Layer 6: Optional Dimensional Shadow Pass (precomputed or analytically evaluated soft shadow field multiplied with subtle warm/cool ambient tint).
   - Layer 7: Optional 8-bit ordered dithering (`±0.5/255`) to eliminate gradient banding on shadow transitions.
5. **Output Encoding:**
   - Desktop: Fast PNG encoder (`png` crate with `Compression::Fast`) or uncompressed BMP on Windows when speed > disk space.
   - Android: Direct RGBA8888 pixel buffer copied directly into `android.graphics.Bitmap` / `SurfaceHolder` (zero PNG encode/decode overhead).

---

# 4. Unbreakable Auto-Display Synchronization Protocol

This is the highest-priority engineering invariant of the project. Display sync must survive hot-plugging, docking/undocking, lid open/close, DPI scaling changes, resolution changes, monitor reordering, sleep/wake, rotation, and foldable transitions without ever leaving a stretched, cropped, blank, or stale wallpaper.

## 4.1 Universal Sync State Machine (Shared Across All Platforms)
1. **Event Ingestion:** OS-native listener emits a raw `DisplayEvent` (never poll on a tight loop).
2. **250 ms Trailing Debounce:** Docking stations and OS display drivers emit bursts of 3–8 events over 100–200 ms. Coalesce all events within a 250 ms window into one reconciliation pass.
3. **Full Display Enumeration:** Re-query all active logical/physical displays from the OS to build `Vec<DisplayGeometry>`.
4. **Diff & Render:** Compare each monitor's `blake3` state hash against `last_applied_hashes`. Render only changed monitors (parallelized via `rayon` or scoped threads if 2+ monitors changed).
5. **Atomic Write-and-Swap:** Write rendered output to `<private_cache_dir>/.tmp_<uuid>.png`, call `sync_all()`, then atomically `rename()` to the target filename so the OS compositor never reads a partial/corrupt file.
6. **Verify & Retry with Backoff:** If the OS wallpaper API returns a transient error (e.g., `RPC_E_SERVERCALL_RETRYLATER` during Windows desktop wake/unlock), retry up to 3 times with exponential backoff (`500 ms`, `1500 ms`, `3000 ms`).

## 4.2 Per-OS Implementation Contracts

| Platform | Event Listeners (Zero Polling) | Geometry & Safe-Area Query | Wallpaper Application API | Critical Platform Gotchas to Handle |
| :--- | :--- | :--- | :--- | :--- |
| **Windows 10/11** | Hidden `HWND_MESSAGE` window: `WM_DISPLAYCHANGE`, `WM_DPICHANGED`, `WM_SETTINGCHANGE` (taskbar/dark mode), `WM_POWERBROADCAST` (`PBT_APMRESUMEAUTOMATIC`), `WTSRegisterSessionNotification` (unlock) | `EnumDisplayMonitors`, `GetMonitorInfoW` (`rcMonitor` vs `rcWork` for taskbar), `GetDpiForMonitor`, Registry/WMI EDID (`WmiMonitorBasicDisplayParams`) | COM `IDesktopWallpaper::SetWallpaper(monitor_id, path)` + `SetPosition(DWPOS_CENTER)` | Always use `DWPOS_CENTER` (1:1 pixel mapping, zero OS scaling). Re-initialize COM cleanly if Explorer restarts (`TaskbarCreated` message). |
| **macOS 13+** | `CGDisplayRegisterReconfigurationCallback`, `NSApplicationDidChangeScreenParametersNotification`, `DistributedNotificationCenter` (`AppleInterfaceThemeChangedNotification`), `NSWorkspace.didWakeNotification` | `NSScreen.screens`, `frame`, `visibleFrame`, `backingScaleFactor`, `safeAreaInsets` (notch), `CGDisplayScreenSize(displayID)` (EDID mm) | `NSWorkspace.shared.setDesktopImageURL(_:for:options:)` per `NSScreen` | **macOS Cache-Busting Bug:** macOS silently ignores `setDesktopImageURL` if the file URL matches the current wallpaper path! Always alternate filenames per monitor (`mat_<id>_a.png` / `mat_<id>_b.png`) and delete the previous file after applying. |
| **Linux (Wayland & X11)** | Wayland: `wl_output` (`geometry`, `mode`, `scale`, `done`) + `xdg-desktop-portal` dark mode signal. X11: `XRRSelectInput` (`RRScreenChangeNotifyMask`, `RROutputChangeNotifyMask`) | Wayland: `wl_output` physical mm + mode px + fractional scale. X11: `XRRGetOutputInfo` + `XRRGetCrtcInfo` + `_NET_WORKAREA` | Wayland wlroots: native `zwlr_layer_shell_v1` (`layer = background`) or `swww`/`swaybg` backend. GNOME: `gsettings` (`picture-uri` & `picture-uri-dark`). KDE: `org.kde.PlasmaShell` DBus `evaluateScript` | Detect compositor cleanly via `WAYLAND_DISPLAY` + `XDG_CURRENT_DESKTOP`. Never shell out with unescaped user strings; pass arguments as `Command::args` arrays only. |
| **Android 10+** | Native `WallpaperService.Engine`: `onSurfaceChanged(holder, format, w, h)`, `onDesiredSizeChanged`, `onConfigurationChanged` (dark mode/rotation), `DisplayManager.DisplayListener` | `WindowManager.currentWindowMetrics`, `DisplayMetrics.xdpi/ydpi`, `WindowInsets.Type.systemBars() \| displayCutout()` | Direct RGBA buffer draw to `SurfaceHolder.lockHardwareCanvas()` (zero intermediate PNG) | **Zero-Loop Rule:** Never run a `Choreographer` / 60fps loop when static! Redraw strictly on `onSurfaceChanged`, `onVisibilityChanged(true)` (if dirty), or config change. Handles foldables & split-screen instantaneously. |
| **iOS 17+** | App foreground `UIScreen.main` + `traitCollectionDidChange` (dark mode) | `UIScreen.main.nativeBounds`, `nativeScale`, device model PPI lookup table, Lock Screen clock + Dynamic Island safe-area map | **Platform Sandbox Limit:** iOS forbids background wallpaper changes. Provide `AppIntents` + one-tap **Apple Shortcuts** (`Set Wallpaper Photo`) automation for Focus/Time/Appearance triggers | Be transparent in UI: guide user through a 30-second built-in Shortcut setup wizard so auto-sync works reliably via iOS native automation. |

---

# 5. Monorepo Structure & Tech Stack

## 5.1 Workspace Layout
```text
gridmat/
├── AGENTS.md                         # Always-active Antigravity root rules
├── .agents/
│   ├── rules/                        # Scoped Antigravity rules (flat .md + YAML trigger)
│   │   ├── rust-core.md
│   │   ├── display-sync.md
│   │   ├── mobile-native.md
│   │   └── security-hardening.md
│   └── skills/                       # Modular Open Agent Skills (SKILL.md + scripts/refs)
│       ├── render-engine-architect/
│       ├── display-sync-engineer/
│       ├── mobile-wallpaper-specialist/
│       ├── security-auditor/
│       ├── debug-forensics-qa/
│       └── release-packaging-ops/
├── Cargo.toml                        # Rust workspace root
├── Cargo.lock                        # Strictly pinned dependencies
├── deny.toml                         # cargo-deny license & advisory policy
├── crates/
│   ├── cuttingmat-core/              # Pure Rust renderer, geometry math, palettes, blake3 hashing
│   ├── cuttingmat-ffi/               # UniFFI bindings for Kotlin (Android) & Swift (iOS)
│   ├── cuttingmat-cli/               # Headless CLI & diagnostics exporter (`gridmat diag`)
│   └── cuttingmat-desktop/           # Lightweight tray daemon + OS display sync + settings UI
├── mobile/
│   ├── android/                      # Kotlin WallpaperService + Jetpack Compose configurator
│   └── ios/                          # SwiftUI configurator + AppIntents Shortcut bridge
├── tests/
│   ├── golden/                       # Golden-image visual regression suite (12 aspect ratios)
│   └── chaos/                        # Fault-injection & display-storm simulation tests
└── .github/workflows/                # CI: test, clippy, cargo-audit, cargo-deny, signed builds
```

## 5.2 Core Dependencies & Resource Budgets
- **Renderer:** `tiny-skia` (pure Rust, zero C++ Skia bloat), `ab_glyph` (embedded font), `blake3` (state hashing), `serde` + `toml` (config).
- **Desktop UI:** `tray-icon` + `egui`/`eframe` (native, zero WebView/Electron RAM overhead) OR Tauri v2 with locked-down CSP if rich HTML UI is preferred (default recommendation: **`egui` + native tray** for `< 20 MB` idle RAM and zero browser attack surface).
- **Hard Performance Budgets (CI-Enforced):**
  - Core static library size: `< 5 MB` (stripped, LTO enabled).
  - Desktop daemon idle RAM: `< 20 MB` (when settings window is closed to tray).
  - Desktop daemon idle CPU: `0.0%` between display events.
  - 4K (`3840×2160`) full-shadow render latency: `< 60 ms` on mid-range CPU; flat grid `< 25 ms`.
  - Android Live Wallpaper idle battery drain: `< 0.1% / 24h` (strictly event-driven redraws).

---

# 6. Antigravity Orchestrator Architecture: Rules, Skills & Agents

Configure the Antigravity workspace following the **Google Antigravity Docs** specification (root `AGENTS.md`, flat `.agents/rules/*.md` with YAML `trigger` frontmatter, and modular `.agents/skills/<name>/SKILL.md` bundles with `scripts/` and `references/`).

## 6.1 Root `AGENTS.md` (Always-Active Invariants)
Instruct Antigravity to create `AGENTS.md` in the repository root enforcing:
1. `#![forbid(unsafe_code)]` inside `crates/cuttingmat-core` (no exceptions).
2. Zero outbound network calls in any runtime binary (100% offline-first).
3. Every OS wallpaper write must use atomic `temp -> fsync -> rename` in a `0700` private cache directory.
4. Every PR/commit must pass `cargo test --workspace`, `cargo clippy -- -D warnings`, `cargo audit`, and golden-image visual diff checks.
5. Never expose raw PII or absolute user paths in diagnostic logs.

## 6.2 Scoped Rules (`.agents/rules/*.md`)
Each rule file lives directly in `.agents/rules/` (flat directory, YAML frontmatter required):
- `rust-core.md`: Deterministic math rules, half-pixel stroke snapping (`floor(x) + 0.5`), canvas allocation caps (`<= 16384px`), zero `unwrap()`/`expect()` in library code.
- `display-sync.md`: Mandatory 250 ms trailing debounce, `blake3` state short-circuiting, macOS filename rotation (`_a`/`_b`), Windows `DWPOS_CENTER` invariant, retry backoff policy.
- `mobile-native.md`: Android zero-loop `WallpaperService` constraint, foldable `DisplayListener` handling, iOS `AppIntents` Shortcut contract, zero unnecessary permissions.
- `security-hardening.md`: Input clamping on TOML/JSON themes, symlink/TOCTOU prevention, command-injection ban (no shell interpolation on Linux), FFI boundary validation.

## 6.3 Specialist Agent Skills (`.agents/skills/<skill-name>/SKILL.md`)

| Skill Folder | Trigger Scope | Bundled Assets (`scripts/` & `references/`) | Core Deliverable |
| :--- | :--- | :--- | :--- |
| `render-engine-architect` | Geometry math, `tiny-skia` layers, textures, shadows, EDID 1:1 scaling | `references/grid-math.md`, `scripts/bench_render.sh` | `crates/cuttingmat-core` + unit/property tests |
| `display-sync-engineer` | Windows/macOS/Linux display listeners, tray daemon, atomic wallpaper application | `references/os-apis.md`, `scripts/test_sync_storm.py` | `crates/cuttingmat-desktop` + platform adapters |
| `mobile-wallpaper-specialist` | UniFFI bridge, Android `WallpaperService`, iOS SwiftUI + Shortcuts | `references/uniffi-contract.udl`, `scripts/build_xcframework.sh` | `crates/cuttingmat-ffi`, `mobile/android`, `mobile/ios` |
| `security-auditor` | Threat modeling, FFI unsafe audit, `cargo-audit`/`cargo-deny`, permissions & IPC review | `references/stride-checklist.md`, `scripts/run_sec_audit.sh` | `SECURITY.md`, `deny.toml`, zero-finding audit report |
| `debug-forensics-qa` | Golden-image visual diffing, chaos fault injection, `gridmat diag` telemetry | `scripts/golden_diff.py`, `scripts/chaos_edid.py` | `tests/golden/`, `tests/chaos/`, `crates/cuttingmat-cli` |
| `release-packaging-ops` | Cross-compilation, `.msi`/`.dmg`/`.AppImage`/`.apk` packaging, SHA-256 & SBOM | `scripts/package_all.sh` | `.github/workflows/release.yml`, reproducible builds |

## 6.4 Multi-Agent Dynamic Workflow Phases
Execute via an Antigravity **Dynamic Workflow** (sequential phases with parallel specialist agents inside each phase):
- **Phase 0 — Bootstrap & Governance (Sequential):** Create monorepo skeleton, `AGENTS.md`, `.agents/rules/*.md`, `.agents/skills/*/SKILL.md`, `deny.toml`, and CI stubs.
- **Phase 1 — Core Engine & Math Proof (Parallel):**
  - *Agent A (`render-engine-architect`):* Implement `cuttingmat-core` geometry, snapping, palettes, blue-noise grain, shadows, and `blake3` caching.
  - *Agent B (`debug-forensics-qa`):* Build `cuttingmat-cli` and the 12-aspect-ratio golden-image visual regression harness + property-based fuzz tests (`proptest`) for grid math.
  - *Gate 1:* 100% pass on math invariants, `< 60 ms` 4K render benchmark, zero pixel-blur on 1x/1.25x/1.5x/2x golden outputs.
- **Phase 2 — Platform Sync & Mobile Shells (Parallel):**
  - *Agent C (`display-sync-engineer`):* Implement Windows, macOS, and Linux display-sync backends + debounced daemon + `egui` tray configurator.
  - *Agent D (`mobile-wallpaper-specialist`):* Implement `cuttingmat-ffi` (UniFFI), Android `WallpaperService` + Compose UI, and iOS SwiftUI + `AppIntents` Shortcut bridge.
  - *Gate 2:* Simulated hot-plug storm, macOS cache-bust test, Android foldable rotation test, and idle RAM/CPU budget verification.
- **Phase 3 — Security Hardening & Chaos QA (Parallel):**
  - *Agent E (`security-auditor`):* Full STRIDE review, `unsafe` audit on OS FFI adapters, fuzzing config parser for OOM/panic bombs, permission audit across AndroidManifest/macOS entitlements, `cargo-audit` + `cargo-deny`.
  - *Agent F (`debug-forensics-qa`):* Chaos testing (corrupt EDID `0×0`, read-only cache dir, rapid sleep/wake, Explorer/compositor restart recovery) + `gridmat diag` bundle verification.
  - *Gate 3:* Zero high/critical vulnerabilities, zero panics under fuzzing, 100% chaos recovery pass.
- **Phase 4 — Release Packaging & Documentation (Sequential):**
  - *Agent G (`release-packaging-ops`):* Wire signed/checksummed GitHub Actions release pipelines, CycloneDX SBOM generation, `README.md`, `CONTRIBUTING.md`, and `SECURITY.md`.

---

# 7. Debugging, Forensics & Observability Architecture

## 7.1 Structured Local-Only Diagnostics
- **Ring-Buffer Structured Logs:** Use Rust `tracing` + `tracing-appender` writing compact JSONL logs capped at 2 MB (2 rotated files) in the OS app-data directory. On Android, route via `Log` with tag `GridMatSync`; on macOS/iOS, use unified `OSLog`.
- **One-Command Forensics Bundle (`gridmat diag --export`):** Generates a sanitized ZIP/JSON report for GitHub issue triage containing:
  - OS & compositor/desktop environment version
  - Enumerated displays (`monitor_id` anonymized hash, physical px, logical px, DPI scale, raw EDID mm, computed safe-area rects)
  - Active `MatConfig` (sanitized)
  - Last 50 sync events with timestamps, debounce coalescing counts, `blake3` hit/miss flags, render durations (ms), and OS API return codes
- **Debug Overlay Mode (Developer Toggle):** Renders visible safe-area bounding boxes (magenta), EDID physical 10 cm calibration bar (cyan), pixel-alignment corner loupe markers, and live monitor ID/resolution stamp directly onto the wallpaper for instant visual verification on real hardware.

## 7.2 Automated Test & Chaos Matrix
1. **Golden-Image Visual Regression (`tests/golden/`):** Automatically renders and verifies exact pixel alignment across 12 canonical profiles:
   - `7680×2160` (32:9 Super Ultrawide), `5160×2160` (21:9 5K2K), `3840×2160` (16:9 4K @ 150% DPI), `3840×2482` (16:10), `2560×1600` (MacBook w/ notch inset), `2256×1504` (3:2 Framework/Surface), `1080×1920` (9:16 portrait monitor), `2732×2048` (iPad), `1320×2868` (iPhone w/ Dynamic Island), `1080×2400` (20:9 Android), `2208×1768` (Foldable inner), `904×2316` (Foldable cover).
2. **Chaos & Fault-Injection Suite (`tests/chaos/`):**
   - Rapid 20-event hot-plug storm in 100 ms (asserts exactly 1 render executed after 250 ms debounce).
   - Malformed EDID (`0×0 mm`, `65535×65535 mm`, negative/NaN values) -> asserts clean fallback without panic.
   - Unwritable/full disk cache -> asserts graceful error surfacing in tray status without crashing daemon.
   - Corrupt `config.toml` -> asserts automatic backup to `config.toml.bak` and clean reset to default config.

---

# 8. Security, Threat Model & Vulnerability Hardening

## 8.1 Threat Model (STRIDE Summary)

| Attack Surface | Threat | Mandatory Mitigation |
| :--- | :--- | :--- |
| **User Config / Imported Themes (`.toml`/`.json`)** | OOM / DoS via extreme canvas dimensions, malformed hex/fonts, or billion-laughs nesting | Strict typed `serde` schema with hard value clamps (`cell_px: 8..=512`, `opacity: 0.0..=1.0`, max file size `64 KB`, zero custom font file loading from untrusted paths in v1). |
| **Wallpaper Cache Filesystem** | Symlink attacks / TOCTOU race conditions in shared `/tmp` directories | Never use `/tmp`. Store generated wallpapers exclusively in user-owned private directories (`%LOCALAPPDATA%\GridMat\cache`, `~/Library/Caches/GridMat`, `$XDG_CACHE_HOME/gridmat`) with `0700` permissions, `O_NOFOLLOW` / `tempfile::NamedTempFile::new_in(cache_dir)`, and atomic `persist()`. |
| **Linux Compositor Integration** | Command injection via malicious monitor names or paths passed to shell commands | Strictly prohibit `sh -c`. Invoke external wallpaper setters (`swww`, `swaybg`, `gsettings`) only via `std::process::Command` with discrete argument arrays and validated canonical paths. |
| **Rust ↔ OS / Mobile FFI Boundary** | Memory corruption, null pointer dereference, or panic unwinding across FFI | `#![forbid(unsafe_code)]` in `cuttingmat-core`. Isolate all Win32/CoreGraphics/X11/Wayland `unsafe` calls in dedicated adapter modules with safety comments. Use `UniFFI` (auto-generates safe panic-catching FFI wrappers) for Kotlin/Swift. |
| **Desktop Settings UI** | XSS / RCE via embedded WebView (if web UI used) | Prefer pure native `egui` (zero browser engine). If Tauri v2 is ever chosen, enforce `default-src 'self'`, disable `eval`, block all external network origins, and lock IPC commands via Tauri v2 Capabilities ACL. |
| **Android & iOS Permissions** | Over-privileged app rejection or data exposure | Android: Request **zero** dangerous permissions (`INTERNET`, `READ_EXTERNAL_STORAGE`, `ACCESS_FINE_LOCATION` must NOT be in `AndroidManifest.xml`). Enforce `android:permission="android.permission.BIND_WALLPAPER"` on the `WallpaperService` and `android:exported="false"` on all internal receivers/activities. |
| **Supply Chain & Distribution** | Compromised transitive crates or tampered release binaries | Commit `Cargo.lock`, enforce `cargo-audit` + `cargo-deny` (fail CI on any RustSec advisory or disallowed license), generate CycloneDX SBOM per release, publish SHA-256 checksums, and sign binaries (Windows Authenticode / macOS Developer ID / Android APK v2+v3 signing). |

---

# 9. Ready-to-Paste Antigravity Orchestrator Kickoff Prompt

Copy and paste the block below directly into **Google Antigravity** (with this specification file attached or placed in the workspace root as `SPEC.md`):

```text
You are the Principal Systems Architect & Antigravity Orchestrator for **GridMat**, an open-source, ultra-lightweight, 100% offline-first procedural Cutting Mat wallpaper engine for Windows, macOS, Linux, Android, and iOS.

Read `SPEC.md` completely before taking any action. Execute this project in strict, verified phases without cutting corners, skipping security checks, or leaving stubbed TODOs:

1. **Phase 0 (Governance & Skills Setup):**
   - Initialize the monorepo layout defined in Section 5.1.
   - Create root `AGENTS.md`, flat `.agents/rules/*.md` (with valid YAML trigger frontmatter), and modular `.agents/skills/<skill>/SKILL.md` directories (with helper scripts/references) as specified in Section 6.
   - Create `deny.toml` and GitHub Actions CI workflows enforcing `cargo clippy -- -D warnings`, `cargo test`, `cargo audit`, and `cargo deny`.

2. **Phase 1 (Core Procedural Engine & Visual Proof):**
   - Activate `render-engine-architect` and `debug-forensics-qa` in parallel.
   - Build `crates/cuttingmat-core` (`#![forbid(unsafe_code)]`) implementing: Flat/Light and Full/Shadow modes, matte PVC blue-noise grain, pixel-perfect symmetric grid snapping (`floor(x)+0.5`), True 1:1 EDID/DPI physical ruler mode with calibration fallback, OS safe-area padding, OLED pixel-shift protection, 30°/45°/60° guides, metric/imperial rulers, 5 curated palettes + custom hex, and `blake3` render short-circuiting.
   - Build `crates/cuttingmat-cli` with `render` and `diag --export` commands.
   - Verify all 12 canonical aspect ratios in `tests/golden/` and prove 4K render latency < 60 ms.

3. **Phase 2 (Unbreakable Auto-Display Sync & Mobile Shells):**
   - Activate `display-sync-engineer` and `mobile-wallpaper-specialist` in parallel.
   - Build `crates/cuttingmat-desktop`: event-driven display listeners (Windows `WM_DISPLAYCHANGE`/`IDesktopWallpaper` with `DWPOS_CENTER`, macOS `CGDisplayRegisterReconfigurationCallback`/`NSWorkspace` with `_a`/`_b` cache-busting rotation, Linux Wayland/X11), 250 ms trailing debounce, atomic temp->fsync->rename writes, and lightweight `egui` tray configurator (< 20 MB idle RAM, 0% idle CPU).
   - Build `crates/cuttingmat-ffi` (UniFFI), `mobile/android` (zero-loop event-driven Kotlin `WallpaperService` with foldable `DisplayListener` and zero dangerous permissions), and `mobile/ios` (SwiftUI + `AppIntents` Shortcuts bridge).

4. **Phase 3 (Security Hardening & Chaos Forensics):**
   - Activate `security-auditor` and `debug-forensics-qa` in parallel.
   - Run the full STRIDE security checklist (Section 8.1), audit every `unsafe` block in OS adapters, fuzz the config parser against OOM/canvas bombs, execute the chaos fault-injection suite (Section 7.2), and fix all findings until zero warnings/vulnerabilities remain.

5. **Phase 4 (Packaging & Documentation):**
   - Activate `release-packaging-ops` to finalize cross-platform release workflows, CycloneDX SBOM, SHA-256 checksums, `README.md`, `CONTRIBUTING.md`, and `SECURITY.md`.

Report concise verification proof (test counts, benchmark timings, binary sizes, and security audit results) at the end of every phase before advancing to the next phase.
```
