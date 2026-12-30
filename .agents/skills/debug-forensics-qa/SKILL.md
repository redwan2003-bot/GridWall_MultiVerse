---
name: debug-forensics-qa
description: Use when building or running cuttingmat-cli diagnostics (gridmat diag --export), golden-image visual regression diffs across the 12 canonical aspect ratios, chaos fault-injection tests, or EDID anomaly verification.
---

# Debug Forensics & QA

Verify visual precision, deterministic outputs, sanitized diagnostics, and fault-injection recovery.

## Procedures

1. **Golden-Image Verification:** Run [golden_diff.py](./scripts/golden_diff.py) to validate all 12 canonical aspect ratios (margin symmetry `<= 1 px`, safe-area clearance, crisp hairline snapping across `1x/1.25x/1.5x/1.75x/2x`, non-overlapping labels, deterministic `blake3` hashes).
2. **EDID & Chaos Forensics:** Run [chaos_edid.py](./scripts/chaos_edid.py) and `cargo test -p cuttingmat-desktop --test chaos_suite`.
3. **Diagnostics Bundle:** Run `gridmat diag --export /path/to/diag.zip` and verify `$HOME`/username redaction and 50-event ring-buffer capping.
