# Security Policy

## Supported Versions

| Version | Supported |
| :--- | :--- |
| `0.1.x` (current `main`) | Yes |

## Reporting a Vulnerability

Please report suspected security vulnerabilities privately via **GitHub Security Advisories** on this repository rather than opening a public issue. Include:
- Affected crate, file path, or platform shell
- Minimal reproduction input (e.g., sanitized config TOML or EDID parameters)
- Expected vs. actual behavior

Please strip `$HOME`, usernames, and raw hardware serials using `gridmat diag --export` before attaching diagnostics.

## Zero-Network Offline Guarantee

GridMat makes **zero outbound network requests** at runtime on any platform:
- `deny.toml` bans `reqwest`, `ureq`, `hyper`, `curl`, and `surf`.
- `mobile/android/app/src/main/AndroidManifest.xml` requests zero dangerous permissions (`INTERNET`, storage, and location are absent).
- `mobile/ios/GridMat/GridMat.entitlements` contains zero network entitlements.

## STRIDE Threat Model & Implemented Mitigations

| Attack Surface | Threat | Mitigation |
| :--- | :--- | :--- |
| **Config / Theme Parser (`.toml` / `.json`)** | OOM/DoS, nesting bombs, invalid colors, ANSI/BiDi spoofing | Rejects `> 64 KiB` (`65_536` bytes) pre-parse; enforces nesting depth `<= 16` (quote-aware TOML header scanning); clamps `target_cell_px` (`8..=512`), `grain_opacity` (`0.0..=0.04`), `shadow_opacity` (`0.0..=1.0`), `oled_max_shift_px` (`0..=6`); strips CSI/OSC ANSI and Unicode BiDi controls (`<= 64` chars); rejects canvas `> 16384` px or `> 512 MiB` RGBA; zero external font loading in v1. |
| **Wallpaper Cache Filesystem** | Symlink/TOCTOU attacks in shared `/tmp` | Rejects `/tmp`, `/private/tmp`, `std::env::temp_dir()`, and symlink ancestors/targets; enforces owner-private Unix mode (`0700`, stripping group/other bits without widening read-only `0500`); writes via `tempfile_in` → `sync_all()` → symlink re-check → atomic `persist()`. |
| **Linux Compositor Integration** | Command injection via monitor names/paths | Zero `sh -c`, `bash -c`, or shell interpolation; discrete `Command::new(...).args([...])` only; validates `monitor_id` (`[A-Za-z0-9._:-]+`, `1..=64`, no leading `-`) and canonicalizes cache paths. |
| **Rust ↔ OS / Mobile FFI Boundary** | Memory corruption, UB, unwind across FFI | `#![forbid(unsafe_code)]` in `cuttingmat-core` and `cuttingmat-cli`; `0` `unsafe` blocks on Linux X11 (`x11rb` pure Rust); isolated `unsafe` only in Windows/macOS adapters with adjacent `// SAFETY:` proofs and AppKit nil checks; UniFFI `catch_unwind` wrappers + strict input validation on Kotlin/Swift boundary. |
| **Desktop Settings UI** | Embedded WebView XSS/RCE | Pure native `egui`/`eframe` (`glow`); zero WebView/browser engine dependencies. |
| **Android & iOS Permissions** | Over-privilege / data exposure | Android: zero dangerous permissions, `allowBackup="false"`, `BIND_WALLPAPER` on service, `exported="false"` on internal components. iOS: empty entitlements plist, on-device `AppIntent` returning PNG `IntentFile`. |
| **Supply Chain & Distribution** | Compromised crates / tampered artifacts | Committed `Cargo.lock`, `cargo audit` (`0 vulnerabilities`), `cargo deny check` (`advisories ok, bans ok, licenses ok, sources ok`), CycloneDX SBOM (`gridmat.cdx.json`), `SHA256SUMS`, and signing/attestation CI hooks. |

### Scoped Non-Vulnerability Maintenance Notices

`deny.toml` keeps all security vulnerability, unsoundness, yanked-crate, license, source, and HTTP-client crate checks strictly set to `deny`. Only five non-CVE `unmaintained`/crate-consolidation notices are explicitly ignored with justification (no blanket `unmaintained = "allow"`):

- **`RUSTSEC-2026-0192` (`ttf-parser 0.25.1` via `ab_glyph 0.2.33`):** `cuttingmat-core` parses solely the compile-time embedded SIL OFL `JetBrainsMono-Regular.ttf` asset with zero external font file loading. Re-evaluate when `ab_glyph` migrates off `ttf-parser 0.25` without breaking the 12 pinned golden `pixel_hash` baselines.
- **`RUSTSEC-2026-0370` (`zvariant 5.15.2`), `RUSTSEC-2026-0371` (`zbus_names 4.3.5`), `RUSTSEC-2026-0372` (`zvariant_derive 5.15.1`) (via Linux `tray-icon 0.29` → `ksni 0.3` → `zbus 5.19`):** Upstream crate-consolidation notices into `zbus 6.0` (no CVEs). Retained over GTK3/`libappindicator` to preserve the `< 20 MiB` resident daemon RSS budget until `tray-icon` cuts a `ksni 0.4` / `zbus 6.0` release.
- **`RUSTSEC-2026-0374` (`basic-toml 0.1.10` via `cuttingmat-ffi` feature `cli` → `uniffi/cli` → `uniffi_bindgen` → `askama 0.16` → `askama_derive`):** Unmaintained notice only (no CVE, no fixed upgrade). Compile-time proc-macro dependency used only by the optional `uniffi-bindgen` CLI generator (never shipped in desktop or mobile runtime binaries).

## Verifying Release Artifacts

```bash
sha256sum -c SHA256SUMS
bash .agents/skills/security-auditor/scripts/run_sec_audit.sh
cargo test -p cuttingmat-core --test security_fuzz
cargo test -p cuttingmat-desktop --test chaos_suite
```
