# GridMat Chaos & Forensics QA Suite

This directory documents how to run GridMat's fault-injection, EDID sanity, recovery, and diagnostics privacy tests (`SPEC.md` Section 7.2.2).

## Rust Integration Chaos Suite (`chaos_suite.rs`)

Located at `crates/cuttingmat-desktop/tests/chaos_suite.rs` (`#![forbid(unsafe_code)]`), it covers:

1. **`hotplug_storm_20_events_debounces_to_single_render`** — bursts 20 `DisplayChanged` events in ~100 ms into `SyncEngine::run_event_loop`, verifies exactly 1 reconciliation render/apply after the `250 ms` trailing debounce window, then replays an identical 20-event storm and asserts 0 additional applies (`blake3` short-circuit cache hit).
2. **`malformed_edids_fallback_cleanly_without_panic`** — runs `0×0 mm`, `65535×65535 mm`, `160×90 mm` stub on `3840×2160`, negative mm (`-100×300`), `NaN`, `+∞`, `-∞`, and missing EDID through `evaluate_edid`, `compute_layout`, and `SyncEngine` in `PhysicalOneToOne` mode, plus malformed raw VESA EDID byte buffers through `parse_edid_physical_mm`.
3. **`readonly_cache_degrades_and_recovers_plus_symlink_and_tmp_refusal`** — verifies refusal of `/tmp/evil-gridmat-cache` (`InsecureCachePath`), symlink target refusal without mutating the decoy file (`SymlinkRejected`), and graceful degraded-mode handling + recovery when a private `0700` cache directory is made read-only (`0500`) and restored.
4. **`corrupt_config_toml_backs_up_and_resets_cleanly`** — verifies truncated/invalid UTF-8 TOML and oversized (`> 64 KiB`) `config.toml` files are backed up verbatim to `config.toml.bak` and reset to `MatConfig::default()`, and that `DisplayEvent::ConfigReloaded` records a `ConfigReloadWarning` telemetry event without panicking.
5. **`transient_apply_retry_backoff_and_compositor_restart_reapply`** — verifies transient `RPC_E_SERVERCALL_RETRYLATER` errors retry with backoff (2 failures, 3rd succeeds, `degraded_status == None`), and that `DisplayEvent::ForceReapply` (emitted on `TaskbarCreated` / compositor restart) bypasses the `blake3` cache hit.
6. **`diag_export_bundle_privacy_and_ring_buffer_cap`** — feeds 75 events into `TelemetryRecorder` and asserts strictly the last 50 are retained, checks `redact_pii` strips `$HOME` and `$USER`, confirms raw `monitor_id` is replaced by a 12-char `blake3` hex prefix, and exercises `gridmat diag --export` when `target/release/gridmat` is available.

### Running `chaos_suite`

```bash
CARGO_TARGET_DIR=/tmp/gridmat-target-chaos cargo test -p cuttingmat-desktop --test chaos_suite -- --nocapture
```

Notes:
- Private test cache directories are created under `$HOME/.cache/gridmat-chaos-test-<pid>-<case>-<seq>` (never `/tmp`, which `cache.rs` rightfully rejects) and automatically removed on test drop.
- On Unix, the `0500` read-only cache check skips automatically if run as `root` (`uid == 0`).
- To include the CLI `gridmat diag --export` sub-check, ensure `target/release/gridmat` is built (`cargo build --release -p cuttingmat-cli`).

## CLI EDID & Diagnostics Script (`chaos_edid.py`)

Located at `.agents/skills/debug-forensics-qa/scripts/chaos_edid.py`, it invokes `cargo run --release -p cuttingmat-cli` across malformed EDID sizes (`0×0`, `65535×65535`, `160×90`, `-100×300`) in `--physical-1to1` mode and validates `gridmat diag --export` produces sanitized JSON capped at 50 events.

### Running `chaos_edid.py`

```bash
python3 .agents/skills/debug-forensics-qa/scripts/chaos_edid.py
```

## Verification Checks

```bash
rustfmt --edition 2021 --check crates/cuttingmat-desktop/tests/chaos_suite.rs
CARGO_TARGET_DIR=/tmp/gridmat-target-chaos cargo clippy -p cuttingmat-desktop --test chaos_suite -- -D warnings
CARGO_TARGET_DIR=/tmp/gridmat-target-chaos cargo test -p cuttingmat-desktop --test chaos_suite -- --nocapture
```
