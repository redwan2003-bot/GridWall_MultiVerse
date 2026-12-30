# GridMat STRIDE Security Checklist (SPEC Section 8.1)

1. **Config / Theme Parser (`.toml` / `.json`)**
   - [ ] Raw size rejected above `64 KiB` (`65_536` bytes) before parsing.
   - [ ] Maximum nesting depth `<= 16` enforced before deserialization.
   - [ ] Hard clamps: `target_cell_px: 8..=512`, `grain_opacity: 0.0..=0.04`, `shadow_opacity: 0.0..=1.0`, `oled_max_shift_px: 0..=6`, `corner_stamp <= 64` printable chars.
   - [ ] Zero custom external font file loading in v1.
   - [ ] Canvas bomb guard: `1..=16384` px per axis and `<= 512 MiB` RGBA allocation.

2. **Wallpaper Cache Filesystem**
   - [ ] Zero writes to shared `/tmp`.
   - [ ] Private user-owned cache directory with `0700` Unix mode.
   - [ ] Symlinked cache root or target rejected.
   - [ ] Atomic write: `NamedTempFile::new_in(cache_dir)` -> `sync_all()` -> `persist()`.

3. **Linux Compositor Integration**
   - [ ] Zero `sh -c`, `bash -c`, or shell string interpolation.
   - [ ] Discrete `Command::new(...).args([...])` invocations only.
   - [ ] Monitor identifiers and canonical cache paths strictly validated.

4. **Rust ↔ OS / Mobile FFI Boundary**
   - [ ] `#![forbid(unsafe_code)]` in `cuttingmat-core` and `cuttingmat-cli`.
   - [ ] Zero `unsafe` in Linux X11 backend (`x11rb` pure Rust).
   - [ ] Every platform `unsafe` block carries a `// SAFETY:` proof comment.
   - [ ] UniFFI catches Rust panics at Kotlin/Swift boundary; inputs validated before render.

5. **Desktop Settings UI**
   - [ ] Pure native `egui`/`eframe` (`glow`), zero embedded WebView/browser engine.

6. **Android & iOS Permissions**
   - [ ] `AndroidManifest.xml` omits `INTERNET`, `READ_EXTERNAL_STORAGE`, `WRITE_EXTERNAL_STORAGE`, `ACCESS_FINE_LOCATION`.
   - [ ] `WallpaperService` protected by `android:permission="android.permission.BIND_WALLPAPER"`.
   - [ ] Internal receivers/activities use `android:exported="false"`.
   - [ ] `GridMat.entitlements` omits network client entitlement.

7. **Supply Chain & Distribution**
   - [ ] `Cargo.lock` committed.
   - [ ] `cargo audit` reports zero vulnerabilities.
   - [ ] `cargo deny check` passes advisories, licenses, bans (no HTTP clients), and sources.
   - [ ] CycloneDX SBOM + SHA-256 checksums generated and verified.
