---
name: display-sync-engineer
description: Use when building or debugging Windows, macOS, and Linux display-change listeners, the 250 ms trailing debounce engine, atomic cache writes, per-monitor blake3 diffing, or the lightweight tray daemon and egui settings process.
---

# Display Sync Engineer

Build and maintain `crates/cuttingmat-desktop` following the Unbreakable Auto-Display Synchronization Protocol.

## Procedures

1. **Follow OS API Contracts:** Read [os-apis.md](./references/os-apis.md) before editing platform adapters.
2. **Enforce Core Sync Invariants:**
   - Strictly event-driven (`0.0%` idle CPU); zero polling loops.
   - 250 ms trailing-edge debounce coalescing bursts into one enumeration pass.
   - Atomic `NamedTempFile::new_in(cache_dir)` -> `sync_all()` -> `persist()` in a `0700` private cache directory (never `/tmp`).
   - 3-attempt exponential retry backoff (`500 ms`, `1500 ms`, `3000 ms`) on transient OS errors.
   - Process-split daemon (`--daemon` must NOT initialize OpenGL/Mesa/`eframe`; spawn `--settings` on demand).
3. **Verify Burst Coalescing & Resource Budgets:** Run [test_sync_storm.py](./scripts/test_sync_storm.py) and `cargo test -p cuttingmat-desktop`.
