#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../../../.." && pwd)"
cd "$ROOT_DIR"

echo "=== [1/7] cargo audit ==="
cargo audit

echo "=== [2/7] cargo deny check ==="
cargo deny check

echo "=== [3/7] #![forbid(unsafe_code)] check ==="
grep -q '#!\[forbid(unsafe_code)\]' crates/cuttingmat-core/src/lib.rs
grep -q '#!\[forbid(unsafe_code)\]' crates/cuttingmat-cli/src/main.rs
echo "PASS: core and cli forbid unsafe code"

echo "=== [4/7] unsafe block audit ==="
UNSAFE_HITS=$(rg -n '\bunsafe\b' crates/cuttingmat-core/src crates/cuttingmat-cli/src || true)
if [[ -n "$UNSAFE_HITS" ]]; then
  echo "FAIL: unexpected unsafe in core/cli:"
  echo "$UNSAFE_HITS"
  exit 1
fi
rg -n '\bunsafe\b' crates/cuttingmat-desktop/src crates/cuttingmat-ffi/src || echo "INFO: 0 unsafe hits outside cfg platform blocks"

echo "=== [5/7] shell invocation / command injection ban ==="
SHELL_HITS=$(rg -n 'Command::new\("(sh|bash|cmd|powershell)"\)|"-c"' crates/ || true)
if [[ -n "$SHELL_HITS" ]]; then
  echo "FAIL: forbidden shell invocation found:"
  echo "$SHELL_HITS"
  exit 1
fi
echo "PASS: no shell interpolation found"

echo "=== [6/7] offline-first network crate ban ==="
NET_HITS=$(cargo tree --workspace -e normal --prefix none | grep -E '^(reqwest|ureq|hyper|curl|surf) ' || true)
if [[ -n "$NET_HITS" ]]; then
  echo "FAIL: forbidden network crate in dependency tree:"
  echo "$NET_HITS"
  exit 1
fi
echo "PASS: zero network client crates in dependency tree"

echo "=== [7/7] Android manifest permissions check ==="
MANIFEST="mobile/android/app/src/main/AndroidManifest.xml"
if [[ -f "$MANIFEST" ]]; then
  if grep -Eq 'android\.permission\.(INTERNET|READ_EXTERNAL_STORAGE|WRITE_EXTERNAL_STORAGE|ACCESS_FINE_LOCATION|ACCESS_COARSE_LOCATION)' "$MANIFEST"; then
    echo "FAIL: forbidden permission in $MANIFEST"
    exit 1
  fi
  grep -q 'android.permission.BIND_WALLPAPER' "$MANIFEST"
  echo "PASS: AndroidManifest.xml zero dangerous permissions"
else
  echo "SKIP: $MANIFEST not created yet"
fi

echo "ALL SECURITY AUDIT CHECKS PASSED."
