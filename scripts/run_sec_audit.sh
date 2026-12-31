#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

search_pattern() {
  local pattern="$1"
  shift
  if command -v rg >/dev/null 2>&1; then
    rg -n "$pattern" "$@" || true
  else
    grep -rnE "$pattern" "$@" || true
  fi
}

echo "=== [1/10] cargo audit ==="
cargo audit

echo "=== [2/10] cargo deny check ==="
cargo deny check

echo "=== [3/10] #![forbid(unsafe_code)] check ==="
grep -q '#!\[forbid(unsafe_code)\]' crates/cuttingmat-core/src/lib.rs
grep -q '#!\[forbid(unsafe_code)\]' crates/cuttingmat-cli/src/main.rs
echo "PASS: core and cli forbid unsafe code"

echo "=== [4/10] unsafe block & // SAFETY: coverage audit ==="
UNSAFE_HITS=$(search_pattern '\bunsafe\b' crates/cuttingmat-core/src crates/cuttingmat-cli/src || true)
if [[ -n "$UNSAFE_HITS" ]]; then
  echo "FAIL: unexpected unsafe in core/cli:"
  echo "$UNSAFE_HITS"
  exit 1
fi

python3 - <<'PY'
import pathlib, re, sys

ALLOWED_UNSAFE_FILES = {
    "crates/cuttingmat-desktop/src/platform/windows.rs",
    "crates/cuttingmat-desktop/src/platform/macos.rs",
}

block_re = re.compile(r'\bunsafe\s*(?:\{|impl\b)')
any_unsafe_re = re.compile(r'\bunsafe\b')
errors = []
warnings = []
count = 0

for path in sorted(pathlib.Path("crates").rglob("*.rs")):
    rel = path.as_posix()
    if "/tests/" in rel or "/src/" not in rel:
        continue
    lines = path.read_text(encoding="utf-8").splitlines()
    for idx, line in enumerate(lines):
        code = line.split("//", 1)[0]
        if any_unsafe_re.search(code) and rel not in ALLOWED_UNSAFE_FILES:
            errors.append(f"unexpected unsafe token outside platform adapters: {rel}:{idx + 1}: {line.strip()}")
        if block_re.search(code):
            count += 1
            found_dist = None
            for back in range(1, 9):
                if idx - back < 0:
                    break
                if "// SAFETY:" in lines[idx - back]:
                    found_dist = back
                    break
            if found_dist is None:
                errors.append(f"missing // SAFETY: comment within 8 lines before: {rel}:{idx + 1}: {line.strip()}")
            elif found_dist > 4:
                warnings.append(f"distant // SAFETY: ({found_dist} lines above) for: {rel}:{idx + 1}: {line.strip()}")

for w in warnings:
    print(f"WARN: {w}")
if errors:
    for e in errors:
        print(f"FAIL: {e}", file=sys.stderr)
    sys.exit(1)
print(f"PASS: {count} unsafe blocks/impls audited; all isolated to Windows/macOS adapters with // SAFETY: comments")
PY

echo "=== [5/10] cuttingmat-core/src zero-unwrap / zero-expect compliance ==="
grep -q '#!\[deny(clippy::unwrap_used, clippy::expect_used)\]' crates/cuttingmat-core/src/lib.rs
UNWRAP_HITS=$(search_pattern '\.(unwrap|expect|unwrap_unchecked|expect_unchecked)\s*\(' crates/cuttingmat-core/src || true)
if [[ -n "$UNWRAP_HITS" ]]; then
  echo "FAIL: unwrap/expect found in cuttingmat-core/src:"
  echo "$UNWRAP_HITS"
  exit 1
fi
echo "PASS: cuttingmat-core/src enforces deny(clippy::unwrap_used, clippy::expect_used) with 0 hits"

echo "=== [6/10] shell invocation / command injection ban ==="
SHELL_HITS=$(search_pattern 'Command::new\("(sh|bash|cmd|powershell)"\)|"-c"|"/c"|sh -c|bash -c|cmd /c' crates/ || true)
if [[ -n "$SHELL_HITS" ]]; then
  echo "FAIL: forbidden shell invocation found:"
  echo "$SHELL_HITS"
  exit 1
fi
echo "PASS: no shell interpolation found"

echo "=== [7/10] offline-first network crate ban ==="
NET_HITS=$(cargo tree --workspace -e normal --prefix none | grep -E '^(reqwest|ureq|hyper|curl|surf) ' || true)
if [[ -n "$NET_HITS" ]]; then
  echo "FAIL: forbidden network crate in dependency tree:"
  echo "$NET_HITS"
  exit 1
fi
echo "PASS: zero network client crates in dependency tree"

echo "=== [8/10] Android manifest permissions & component export check ==="
MANIFEST="mobile/android/app/src/main/AndroidManifest.xml"
if [[ -f "$MANIFEST" ]]; then
  if grep -Eq 'android\.permission\.(INTERNET|READ_EXTERNAL_STORAGE|WRITE_EXTERNAL_STORAGE|ACCESS_FINE_LOCATION|ACCESS_COARSE_LOCATION|READ_CALENDAR|WRITE_CALENDAR)' "$MANIFEST"; then
    echo "FAIL: forbidden permission in $MANIFEST"
    exit 1
  fi
  grep -q 'android.permission.BIND_WALLPAPER' "$MANIFEST"
  grep -q 'android:allowBackup="false"' "$MANIFEST"
  python3 - <<'PY'
import sys, xml.etree.ElementTree as ET

ANDROID_NS = "{http://schemas.android.com/apk/res/android}"
tree = ET.parse("mobile/android/app/src/main/AndroidManifest.xml")
root = tree.getroot()
app = root.find("application")
if app is None:
    print("FAIL: missing <application> in AndroidManifest.xml", file=sys.stderr)
    sys.exit(1)

for tag in ("service", "receiver", "provider", "activity", "activity-alias"):
    for comp in app.findall(tag):
        name = comp.get(f"{ANDROID_NS}name", "<unnamed>")
        exported = comp.get(f"{ANDROID_NS}exported")
        perm = comp.get(f"{ANDROID_NS}permission")
        actions = [
            a.get(f"{ANDROID_NS}name")
            for a in comp.findall(".//action")
        ]
        if tag == "service" and "android.service.wallpaper.WallpaperService" in actions:
            if perm != "android.permission.BIND_WALLPAPER":
                print(f"FAIL: wallpaper service {name} missing BIND_WALLPAPER permission", file=sys.stderr)
                sys.exit(1)
        elif tag == "activity" and "android.intent.action.MAIN" in actions:
            # Launcher activity must be exported on Android 12+.
            continue
        elif exported != "false":
            print(f"FAIL: internal {tag} {name} must set android:exported=\"false\" (got {exported!r})", file=sys.stderr)
            sys.exit(1)
print("PASS: AndroidManifest.xml zero dangerous permissions, allowBackup=false, BIND_WALLPAPER enforced, internal components non-exported")
PY
else
  echo "SKIP: $MANIFEST not created yet"
fi

echo "=== [9/10] iOS GridMat.entitlements network & sandbox check ==="
ENTITLEMENTS="mobile/ios/GridMat/GridMat.entitlements"
if [[ -f "$ENTITLEMENTS" ]]; then
  python3 - <<'PY'
import plistlib, sys

with open("mobile/ios/GridMat/GridMat.entitlements", "rb") as f:
    data = plistlib.load(f)

if not isinstance(data, dict):
    print("FAIL: GridMat.entitlements root is not a dictionary", file=sys.stderr)
    sys.exit(1)

forbidden = [
    k for k in data
    if "network" in k.lower() or "internet" in k.lower()
]
if forbidden:
    print(f"FAIL: forbidden network entitlement(s) in GridMat.entitlements: {forbidden}", file=sys.stderr)
    sys.exit(1)

print(f"PASS: GridMat.entitlements valid plist with zero network entitlements ({len(data)} keys)")
PY
  IOS_API_HITS=$(search_pattern '\b(EKEventStore|CLLocationManager|URLSession)\b' mobile/ios/GridMat)
  if [[ -n "$IOS_API_HITS" ]]; then
    echo "FAIL: forbidden calendar/location/network API found in mobile/ios/GridMat"
    echo "$IOS_API_HITS"
    exit 1
  fi
  echo "PASS: mobile/ios/GridMat contains zero EKEventStore/CLLocationManager/URLSession references"
else
  echo "SKIP: $ENTITLEMENTS not created yet"
fi

echo "=== [10/10] Supply-chain & native UI check ==="
test -f Cargo.lock || { echo "FAIL: Cargo.lock missing"; exit 1; }
WEBVIEW_HITS=$(cargo tree --workspace -e normal --prefix none | grep -E '^(wry|webkit2gtk|tao|cef) ' || true)
if [[ -n "$WEBVIEW_HITS" ]]; then
  echo "FAIL: forbidden WebView crate in dependency tree:"
  echo "$WEBVIEW_HITS"
  exit 1
fi
echo "PASS: Cargo.lock committed and zero embedded WebView crates"

echo "ALL SECURITY AUDIT CHECKS PASSED."
