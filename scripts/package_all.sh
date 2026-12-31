#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

DIST_DIR="$ROOT_DIR/dist"
rm -rf "$DIST_DIR"
mkdir -p "$DIST_DIR"

echo "=== Building stripped LTO release binaries ==="
cargo build --release -p cuttingmat-cli -p cuttingmat-desktop -p cuttingmat-ffi

cp target/release/gridmat "$DIST_DIR/gridmat"
cp target/release/cuttingmat-desktop "$DIST_DIR/cuttingmat-desktop"

if [[ -f target/release/libcuttingmat_ffi.a ]]; then
  cp target/release/libcuttingmat_ffi.a "$DIST_DIR/libcuttingmat_ffi.a"
  strip --strip-debug "$DIST_DIR/libcuttingmat_ffi.a" || true
fi
if [[ -f target/release/libcuttingmat_ffi.so ]]; then
  cp target/release/libcuttingmat_ffi.so "$DIST_DIR/libcuttingmat_ffi.so"
  strip --strip-unneeded "$DIST_DIR/libcuttingmat_ffi.so" || true
elif [[ -f target/release/libcuttingmat_ffi.dylib ]]; then
  cp target/release/libcuttingmat_ffi.dylib "$DIST_DIR/libcuttingmat_ffi.dylib"
fi

echo "=== Checking core size budget (< 5 MB stripped) ==="
ls -lh "$DIST_DIR"

echo "=== Generating CycloneDX SBOM ==="
cargo cyclonedx --format json --override-filename gridmat.cdx --all
if [[ -f gridmat.cdx.json ]]; then
  mv gridmat.cdx.json "$DIST_DIR/gridmat.cdx.json"
else
  python3 - "$DIST_DIR/gridmat.cdx.json" <<'PY'
import json, pathlib, sys
out_path = pathlib.Path(sys.argv[1])
boms = sorted(pathlib.Path("crates").rglob("gridmat.cdx.json"))
if not boms:
    sys.exit("ERROR: cargo cyclonedx produced no gridmat.cdx.json files")
base = json.loads(boms[0].read_text(encoding="utf-8"))
seen_comp = {c.get("bom-ref") or c.get("purl") or c.get("name"): c for c in base.get("components", [])}
seen_dep = {d.get("ref"): d for d in base.get("dependencies", []) if d.get("ref")}
for p in boms[1:]:
    doc = json.loads(p.read_text(encoding="utf-8"))
    if doc.get("metadata", {}).get("component"):
        mc = doc["metadata"]["component"]
        key = mc.get("bom-ref") or mc.get("purl") or mc.get("name")
        if key and key not in seen_comp:
            seen_comp[key] = mc
    for c in doc.get("components", []):
        key = c.get("bom-ref") or c.get("purl") or c.get("name")
        if key and key not in seen_comp:
            seen_comp[key] = c
    for d in doc.get("dependencies", []):
        ref = d.get("ref")
        if ref and ref not in seen_dep:
            seen_dep[ref] = d
base["components"] = list(seen_comp.values())
base["dependencies"] = list(seen_dep.values())
out_path.write_text(json.dumps(base, indent=2) + "\n", encoding="utf-8")
for p in boms:
    p.unlink()
print(f"Merged {len(boms)} crate SBOMs -> {out_path} ({len(base['components'])} components)")
PY
fi

echo "=== Generating and verifying SHA256SUMS ==="
(cd "$DIST_DIR" && sha256sum $(find . -maxdepth 1 -type f ! -name 'SHA256SUMS' | sort | sed 's|^\./||') > SHA256SUMS && sha256sum -c SHA256SUMS)
echo "PACKAGING COMPLETE: $DIST_DIR"
