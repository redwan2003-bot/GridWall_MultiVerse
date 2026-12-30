# GridMat — Always-Active Workspace Rules

These invariants apply to every file, crate, mobile shell, script, and agent turn inside this repository.

## Mandatory Invariants (Zero Exceptions)

1. **Pure Safe Core:** `#![forbid(unsafe_code)]` is mandatory in `crates/cuttingmat-core` (and `crates/cuttingmat-cli`). Any platform `unsafe` code is strictly isolated to OS adapter modules in `crates/cuttingmat-desktop` (`#[cfg(target_os = "windows")]`, `#[cfg(target_os = "macos")]`) or generated UniFFI glue, and every `unsafe` block requires a concise `// SAFETY:` proof comment.
2. **100% Offline-First:** Zero outbound network calls in any runtime binary or mobile app. HTTP/network client crates (`reqwest`, `ureq`, `hyper`, `curl`, `surf`) are banned by `deny.toml`. Android `INTERNET` permission is forbidden.
3. **Atomic Private Cache Writes:** Every OS wallpaper file write MUST use atomic `temp -> sync_all() -> rename/persist()` inside a user-owned `0700` private cache directory (`%LOCALAPPDATA%\GridMat\cache`, `~/Library/Caches/GridMat`, `$XDG_CACHE_HOME/gridmat`). Never write generated wallpapers to shared `/tmp`. Reject symlinks and TOCTOU targets.
4. **Mandatory Verification Gate:** Every commit/PR must pass:
   - `cargo fmt --all -- --check`
   - `cargo clippy --workspace --all-targets -- -D warnings`
   - `cargo test --workspace`
   - `cargo audit`
   - `cargo deny check`
   - Golden-image visual diff checks (`tests/golden/` across 12 aspect ratios)
5. **Privacy & PII Hygiene:** Never log raw PII, usernames, or absolute user home paths in diagnostic logs or `gridmat diag --export` bundles. Always anonymize `monitor_id` values via `blake3` hash prefixes and redact `$HOME`.

## Clean-Room IP Boundary

- Zero copyrighted asset reuse: never copy, trace, bundle, or reverse-engineer commercial cutting-mat raster packs, shadow masks, or palettes.
- All geometry, textures, shadows, and typography are synthesized mathematically at runtime from original Rust code and SIL OFL 1.1 fonts (`JetBrains Mono`).
- Dual-licensed `MIT OR Apache-2.0`.

## Scoped Rules & Specialist Skills

- Scoped rules live in `.agents/rules/` (`rust-core.md`, `display-sync.md`, `mobile-native.md`, `security-hardening.md`).
- Modular specialist skills live in `.agents/skills/<name>/SKILL.md`:
  - `render-engine-architect`
  - `display-sync-engineer`
  - `mobile-wallpaper-specialist`
  - `security-auditor`
  - `debug-forensics-qa`
  - `release-packaging-ops`
