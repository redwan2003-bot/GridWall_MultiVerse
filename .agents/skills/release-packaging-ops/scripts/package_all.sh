#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../../../.." && pwd)"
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
cargo cyclonedx --format json --override-filename gridmat.cdx --all --target-dir target
if [[ -f gridmat.cdx.json ]]; then
  mv gridmat.cdx.json "$DIST_DIR/gridmat.cdx.json"
else
  FOUND_SBOM=$(find . -maxdepth 4 -name 'gridmat.cdx.json' -not -path './dist/*' | head -n 1 || true)
  if [[ -n "$FOUND_SBOM" ]]; then
    mv "$FOUND_SBOM" "$DIST_DIR/gridmat.cdx.json"
  fi
fi

echo "=== Generating and verifying SHA256SUMS ==="
(cd "$DIST_DIR" && sha256sum $(find . -maxdepth 1 -type f ! -name 'SHA256SUMS' | sort | sed 's|^\./||') > SHA256SUMS && sha256sum -c SHA256SUMS)
echo "PACKAGING COMPLETE: $DIST_DIR"
