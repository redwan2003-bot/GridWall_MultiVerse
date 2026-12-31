#!/usr/bin/env bash
set -euo pipefail

VERSION="${1:-0.1.0}"
ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT_DIR"

DIST_BIN="${MACOS_BIN_DIR:-dist-macos}"
OUT_DIR="${MACOS_OUT_DIR:-releases/macos}"
APP_DIR="$OUT_DIR/GridMat.app"
DMG_STAGE="$OUT_DIR/dmg-stage"
ICONSET_DIR="$OUT_DIR/AppIcon.iconset"

if [[ ! -x "$DIST_BIN/gridmat" || ! -x "$DIST_BIN/cuttingmat-desktop" ]]; then
  echo "ERROR: expected executables at $DIST_BIN/gridmat and $DIST_BIN/cuttingmat-desktop" >&2
  exit 1
fi

rm -rf "$APP_DIR" "$DMG_STAGE" "$ICONSET_DIR"
mkdir -p "$APP_DIR/Contents/MacOS" "$APP_DIR/Contents/Resources" "$DMG_STAGE" "$ICONSET_DIR"

cp "$DIST_BIN/gridmat" "$APP_DIR/Contents/MacOS/gridmat"
cp "$DIST_BIN/cuttingmat-desktop" "$APP_DIR/Contents/MacOS/cuttingmat-desktop"
cp "packaging/macos/Info.plist" "$APP_DIR/Contents/Info.plist"

cat > "$APP_DIR/Contents/MacOS/GridMat" <<'LAUNCHER'
#!/usr/bin/env bash
DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
if [[ $# -eq 0 ]]; then
  exec "$DIR/cuttingmat-desktop" --settings
else
  exec "$DIR/cuttingmat-desktop" "$@"
fi
LAUNCHER
chmod +x "$APP_DIR/Contents/MacOS/GridMat" "$APP_DIR/Contents/MacOS/cuttingmat-desktop" "$APP_DIR/Contents/MacOS/gridmat"

# Build AppIcon.icns from 1024x1024 master PNG when macOS iconutil/sips are available.
ICON_SRC="mobile/ios/GridMat/Assets.xcassets/AppIcon.appiconset/AppIcon-1024.png"
if [[ -f "$ICON_SRC" ]] && command -v sips >/dev/null 2>&1 && command -v iconutil >/dev/null 2>&1; then
  for sz in 16 32 128 256 512; do
    sips -z "$sz" "$sz" "$ICON_SRC" --out "$ICONSET_DIR/icon_${sz}x${sz}.png" >/dev/null
    dbl=$((sz * 2))
    sips -z "$dbl" "$dbl" "$ICON_SRC" --out "$ICONSET_DIR/icon_${sz}x${sz}@2x.png" >/dev/null
  done
  iconutil -c icns "$ICONSET_DIR" -o "$APP_DIR/Contents/Resources/AppIcon.icns"
fi

if [[ -n "${APPLE_CODESIGN_IDENTITY:-}" ]]; then
  codesign --force --options runtime --timestamp --sign "$APPLE_CODESIGN_IDENTITY" "$APP_DIR/Contents/MacOS/gridmat"
  codesign --force --options runtime --timestamp --sign "$APPLE_CODESIGN_IDENTITY" "$APP_DIR/Contents/MacOS/cuttingmat-desktop"
  codesign --force --options runtime --timestamp --sign "$APPLE_CODESIGN_IDENTITY" "$APP_DIR"
else
  codesign --force --sign - "$APP_DIR/Contents/MacOS/gridmat"
  codesign --force --sign - "$APP_DIR/Contents/MacOS/cuttingmat-desktop"
  codesign --force --sign - "$APP_DIR"
fi

# Create drag-and-drop DMG with /Applications link.
cp -R "$APP_DIR" "$DMG_STAGE/GridMat.app"
ln -s /Applications "$DMG_STAGE/Applications"
DMG_OUT="$OUT_DIR/GridMat-${VERSION}-macos-universal.dmg"
rm -f "$DMG_OUT"
hdiutil create -volname "GridMat" -srcfolder "$DMG_STAGE" -ov -format UDZO "$DMG_OUT"

# Create native macOS installer .pkg.
PKG_OUT="$OUT_DIR/GridMat-${VERSION}-macos-universal.pkg"
rm -f "$PKG_OUT"
pkgbuild \
  --component "$APP_DIR" \
  --install-location /Applications \
  --identifier org.gridmat.macos \
  --version "$VERSION" \
  "$PKG_OUT"

rm -rf "$DMG_STAGE" "$ICONSET_DIR"
echo "BUILT: $DMG_OUT and $PKG_OUT"
