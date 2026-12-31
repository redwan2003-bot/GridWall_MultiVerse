# Contributing to GridMat

Thank you for contributing to GridMat. Please review these non-negotiable engineering and IP invariants before opening a pull request.

## 1. Clean-Room Intellectual Property Rule

- **Zero copyrighted asset reuse:** Do not bundle, trace, copy, or reverse-engineer commercial cutting-mat raster packs, shadow masks, or palette files.
- All geometry, textures, shadows, and typography must remain 100% procedurally generated from original Rust code and SIL OFL 1.1 fonts (`JetBrains Mono`).
- All contributions are dual-licensed under `MIT OR Apache-2.0`.

## 2. Mandatory Architecture Invariants

- **Pure Safe Core:** `#![forbid(unsafe_code)]` and `#![deny(clippy::unwrap_used, clippy::expect_used)]` are required in `crates/cuttingmat-core` (and `#![forbid(unsafe_code)]` in `crates/cuttingmat-cli`). Any platform `unsafe` block must stay isolated inside `#[cfg(target_os = "windows")]` or `#[cfg(target_os = "macos")]` with a concise `// SAFETY:` proof comment directly above it.
- **100% Offline-First:** Do not add network/HTTP client crates (`reqwest`, `ureq`, `hyper`, `curl`, `surf`) or Android `INTERNET` / iOS network entitlements.
- **Atomic Private Cache Writes:** Never write runtime wallpaper files to shared `/tmp`. Use `tempfile_in` inside a user-owned `0700` private cache dir, `sync_all()`, reject symlinks, and atomically `persist()`.
- **No Shell Interpolation:** Invoke external Linux setters solely via `std::process::Command::new(...).args([...])` with validated monitor IDs and canonical cache paths.
- **Zero-Polling Idle Behavior:** Desktop listeners and Android `WallpaperService` must remain strictly event-driven (`0.0%` idle CPU, `< 20 MiB` idle daemon RSS).

## 3. Local Development & Verification Checklist

Every pull request must pass:

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo run --release -p cuttingmat-cli -- bench --assert-budgets
python3 scripts/golden_diff.py --verify
python3 scripts/chaos_edid.py
bash scripts/run_sec_audit.sh
```

If an intentional rendering change updates pixel output hashes across the 12 canonical aspect ratios, regenerate `tests/golden/manifest.json` with `UPDATE_GOLDEN=1 cargo test -p cuttingmat-core --test golden_suite` and explain the visual change in your PR description.

## 4. Packaging & Verification Scripts

Repository automation scripts live in `scripts/`:
- `scripts/run_sec_audit.sh` — 10-check STRIDE security audit
- `scripts/golden_diff.py` — 12 canonical aspect-ratio golden-image suite
- `scripts/chaos_edid.py` — malformed EDID & diagnostics chaos suite
- `scripts/verify_calendar_dates.py` — perpetual calendar verification (2020–2040)
- `scripts/package_all.sh` — stripped release binaries, SBOM & SHA-256 sums
- `scripts/build_xcframework.sh` — UniFFI bindings & Apple XCFramework builder
