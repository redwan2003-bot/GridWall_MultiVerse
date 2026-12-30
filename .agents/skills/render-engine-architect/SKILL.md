---
name: render-engine-architect
description: Use when architecting, implementing, optimizing, or verifying cuttingmat-core geometry math, tiny-skia rendering layers, blue-noise grain, directional shadows, solar sync, OLED pixel-shift, EDID 1:1 scaling, typography, or blake3 caching.
---

# Render Engine Architect

Implement and verify `crates/cuttingmat-core` strictly offline, safe (`#![forbid(unsafe_code)]`), deterministic, and fast.

## Procedures

1. **Follow Mathematical Contracts:** Read [grid-math.md](./references/grid-math.md) before modifying geometry, snapping, EDID sanity guards, OLED Lissajous shift, solar curves, or shadow LUT shaders.
2. **Maintain Safety & Error Hygiene:**
   - Keep `#![forbid(unsafe_code)]` and `#![deny(clippy::unwrap_used, clippy::expect_used)]` at crate root.
   - Guard all dimensions (`1..=16384`, RGBA buffer `<= 512 MiB`) before allocating.
3. **Verify Performance Budgets:** Run [bench_render.sh](./scripts/bench_render.sh) after rendering changes. Targets:
   - `3840x2160` Flat: `< 25 ms`
   - `3840x2160` Full-Shadow: `< 60 ms`
   - `blake3` cache-hit short-circuit: `< 0.05 ms`
4. **Validate Determinism & Invariants:** Run `cargo test -p cuttingmat-core` including `proptest` geometry properties.
