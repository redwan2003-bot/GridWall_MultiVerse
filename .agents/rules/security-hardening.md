---
trigger: always_on
description: Security hardening invariants for config parsing, cache filesystem safety, Linux subprocess invocation, FFI boundaries, and supply-chain checks.
---

# Security Hardening Rules

1. **Config / Theme Parsing:** Reject config/theme inputs exceeding `64 KiB` (`65_536` bytes) before parsing. Enforce max nesting depth `<= 16`. Strictly clamp `target_cell_px` (`8..=512`), `grain_opacity` (`0.0..=0.04`), `shadow_opacity` (`0.0..=1.0`), `oled_max_shift_px` (`0..=6`), and corner stamp length (`<= 64` printable chars). Disallow loading arbitrary external font paths in v1.
2. **Symlink & TOCTOU Prevention:** Never write runtime cache files in `/tmp`. Verify the cache root is a real user-owned directory (not a symlink) with `0700` permissions on Unix. Create temp files inside that directory using `tempfile::Builder::tempfile_in`, call `sync_all()`, and atomically `persist()` after rejecting symlink targets.
3. **Command Injection Ban:** Strictly prohibit `sh -c`, `bash -c`, `cmd /c`, or string-concatenated shell execution anywhere in Rust code. Invoke Linux desktop setters (`gsettings`, `swww`, `swaybg`, `plasma-apply-wallpaperimage`, `feh`) exclusively via `std::process::Command::new` with discrete `.args([...])`, validated monitor IDs, and canonicalized cache paths.
4. **Isolated `unsafe` Blocks:** `cuttingmat-core` and `cuttingmat-cli` enforce `#![forbid(unsafe_code)]`. Every `unsafe` block in OS adapter modules must carry a `// SAFETY:` comment explaining pointer validity, lifetime, alignment, and thread-safety guarantees.
5. **PII & Log Hygiene:** Redact `$HOME` and OS username from all structured logs and `gridmat diag --export` bundles. Hash `monitor_id` via `blake3` prefix.
6. **Supply Chain:** Keep `Cargo.lock` committed. Pass `cargo audit` and `cargo deny check` (zero advisories, zero network client crates, compatible OSS licenses).
