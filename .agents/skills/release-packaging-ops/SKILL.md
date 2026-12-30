---
name: release-packaging-ops
description: Use when building stripped release artifacts, packaging .msi/.dmg/.AppImage/.apk releases, generating CycloneDX SBOMs and SHA-256 checksums, verifying binary size budgets, or maintaining README.md, CONTRIBUTING.md, and SECURITY.md.
---

# Release Packaging Ops

Produce reproducible, checksummed, SBOM-documented releases within GridMat's hard binary size budgets.

## Procedures

1. **Run Local Packaging Script:** Execute [package_all.sh](./scripts/package_all.sh) to build stripped LTO release binaries (`gridmat`, `cuttingmat-desktop`, `libcuttingmat_ffi.a`, `libcuttingmat_ffi.so`), generate `dist/gridmat.cdx.json` via `cargo cyclonedx`, emit `dist/SHA256SUMS`, and verify checksums + size budget (`libcuttingmat_ffi.a < 5 MB`).
2. **Release CI Workflow:** Maintain `.github/workflows/release.yml` for cross-platform builds (`.tar.gz`/`.AppImage`, `.dmg`, `.msi`, `.apk`, XCFramework) with signing hooks and artifact attestations.
3. **Documentation Sync:** Keep `README.md`, `CONTRIBUTING.md`, and `SECURITY.md` aligned with verified benchmark timings, test counts, and STRIDE guarantees.
